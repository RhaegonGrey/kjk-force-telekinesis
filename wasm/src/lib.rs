//! Force Telekinesis, the part that changes the game.
//!
//! - `kjk_on_damage` sees the blow of the power's impact script, takes its
//!   damage away and marks the target as caught.
//! - `kjk_on_action` runs when the view module sends one of the mod's inputs.
//!   It rolls the chance for a caught target, deals the damage of an impact and
//!   makes the body limp there.
//! - `kjk_component_tick` runs once per step. It tells the lifted body where
//!   to float, takes the Force points and starts the throw.
//! - `kjk_move_tick` moves the lifted or thrown body, and sees the holder's
//!   attack button.
//!
//! Distances and speeds in `kjk_move_tick` are in Jedi Academy units. One
//! metre is about 39.37 units.
#![no_std]

use core::panic::PanicInfo;

use mod_abi::sim_v7::{
    CombatSheetView, CombatantEntry, ModSettingHeader, SimActorSummary, SimCmdApplyTempRoundMod,
    SimCmdDealCombatBlow, SimCmdEmitFloatingFeedback, SimCmdEmitModNotice, SimCmdSetFighterTarget, actor_flags, combatant_flags, cc_flags as cc,
    feedback_kind, sim_cmd, temp_mod_flags,
};
use mod_abi::wasm::{NOTICE_SEAT_BROADCAST, host};
use mod_abi::{
    CmdKind, EffectCmd, NO_ID, SourceKind, action_call, component_tick_call, damage_call, motion_call, motion_out_flags as mof, read_f32_le,
    read_u16_le, read_u32_le, write_f32_le, write_u16_le, write_u32_le,
};

mod_abi::export_io_buffer!();

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

// ---------------------------------------------------------------- balance

/// Force points per second while enemies are held, by rank of Telekinesis.
const DRAIN_FP_PER_S: [i32; 3] = [8, 10, 12];
/// The most enemies that each rank holds.
const MOST_HELD: [u32; 3] = [1, 2, 3];
/// Damage of the grip itself, in percent of the user's level, by rank.
const GRIP_DAMAGE: [i32; 3] = [0, 75, 125];
/// The shockwave of a Master's slam: how far it reaches in metres, its damage
/// as a part of the slam's, and the part of that left at its edge.
const WAVE_M: f32 = 6.0;
const WAVE_DAMAGE: f32 = 0.75;
const WAVE_EDGE: f32 = 0.5;
/// How long the shockwave keeps an enemy down, in milliseconds.
const WAVE_DOWN_MS: u64 = 1200;
/// The longest hold.
const HOLD_MS: u32 = 4000;
/// How long the push pose shows after a throw.
const THROW_POSE_MS: u32 = 450;
/// The grip's strength: a base, and more for level, Wisdom, Charisma and
/// each rank of Force Push.
const BASE_GRIP: f32 = 20.0;
const GRIP_PER_LEVEL: f32 = 7.0;
const GRIP_PER_MOD: f32 = 4.0;
const GRIP_PER_RANK: f32 = 15.0;
/// The chance never leaves these bounds, in percent.
const LEAST_CHANCE: f32 = 3.0;
const MOST_CHANCE: f32 = 95.0;
/// Speed of a throw without Force Push and with each of its ranks, in units
/// per second.
const THROW_SPEED: [f32; 4] = [520.0, 580.0, 660.0, 740.0];
/// The fall of a thrown body, in units per second squared. It is close to
/// the gravity of the drawn ragdoll, so that both fly the same way.
const THROW_GRAVITY: f32 = 460.0;
/// Damage per metre per second of speed lost in the impact, by rank.
const DAMAGE_PER_MPS: [f32; 4] = [0.6, 0.7, 0.9, 1.1];
/// Impacts slower than this do no damage, in units per second.
const SOFT_IMPACT: f32 = 200.0;
/// A thrown body also hits hostile characters this close, in metres.
const SPLASH_M: f32 = 2.2;

/// Where the body floats: this far ahead of the player and above the player's
/// middle, in units.
const HOLD_AHEAD: f32 = 125.0;
const HOLD_UP: f32 = 50.0;
/// The room between two bodies side by side, in units.
const HOLD_APART: f32 = 50.0;
/// How long after the lift the places in the row may still change.
const SORT_MS: u32 = 150;

/// A throw rises by at least this angle, so that the body flies in an arc.
const LOFT_DEG: f32 = 7.0;
/// Looking down more steeply than this slams the body into the floor, at the
/// place the view points to.
const SLAM_DEG: f32 = 15.0;
/// The player's eyes above the floor, and the floor below the player's
/// middle, in units.
const EYES: f32 = 64.0;
const FEET: f32 = 24.0;
/// How long a thrown body stays down, counted from the throw.
const DOWN_MS: u64 = 1500;

/// How much of its speed a body keeps along the floor when it lands, and how
/// much of it throws the body back from a wall.
const SKID: f32 = 0.2;
const REBOUND: f32 = 0.45;
/// The fastest of both, in units per second, and how long they last. The way
/// back from a wall has to be about 30 cm: a ragdoll that starts with a limb
/// inside the wall is flung away by it.
const MOST_SKID: f32 = 100.0;
const MOST_REBOUND: f32 = 260.0;
const SKID_MS: f32 = 100.0;

const UNITS_PER_M: f32 = 39.37;

// --------------------------------------------------------------- the row

/// The 32 bytes of the component `tk`.
#[derive(Clone, Copy)]
struct Row {
    role: u8,
    flags: u8,
    /// Player: the rank of Force Push, and 16 times the rank of Telekinesis.
    /// Caught body: its number in the script, and 16 times that rank. Held
    /// body: its place in the row of bodies. Later: its speed at the impact.
    val: u16,
    /// Player: how many bodies. Body: the player.
    other: u32,
    since: u32,
    /// Player: place. Held body: where to float. Thrown body: its velocity.
    /// Body after an impact: its skid.
    vec: [f32; 3],
    /// Player: the view. Thrown body: its place on the map (x and y) one step
    /// before.
    pitch: f32,
    yaw: f32,
}

const HOLDER: u8 = 1;
const HELD: u8 = 2;
const THROWN: u8 = 3;
const IMPACT: u8 = 4;
/// The player just threw, and shows the push.
const THREW: u8 = 5;
/// The power's script caught this body, and the chance is not rolled yet.
const CAUGHT: u8 = 6;

/// The player let go: out of Force points, stunned or knocked down.
const LET_GO: u8 = 1;
/// The thrown body has not got its speed yet.
const LAUNCH: u8 = 2;
/// The holder let the attack button go since the lift, so that a swing that
/// was already on its way does not throw.
const READY: u8 = 4;
/// The holder pressed the attack button.
const THROW: u8 = 32;
/// The held body has its first place to float to.
const PLACED: u8 = 8;
/// Set by every component tick and cleared by the body's own movement. Dead
/// bodies do not move by themselves, so the bit then stays set.
const ASKED: u8 = 16;
/// The power's script was told about the throw, and the body is down.
const TOLD: u8 = 64;
/// The impact of this body sets off the shockwave.
const WAVE: u8 = 128;
/// Another body of the same throw made the shockwave already.
const QUIET: u8 = 4;
/// The push of the impact made the body limp.
const LIMP: u8 = 1;
/// Row flag of a thrown body: it goes to the floor, whose height is in `val`.
const SLAMS: u8 = 16;
/// Row flag of a thrown body: it came down on somebody and slides off. `pitch`
/// keeps the speed of the slam, which makes the damage.
const SLIDES: u8 = 8;
/// How far above the floor counts as lying on somebody, the speed at which the
/// body slides off, and the longest time it may take.
const ON_TOP: f32 = 30.0;
const SLIDE_SPEED: f32 = 120.0;
const SLIDE_MS: u32 = 700;
/// The push that makes a body limp comes this long after the impact. The game
/// starts a ragdoll with the speed at which the body is drawn, which is still
/// that of the flight for a moment, and the ragdoll would slide on for metres.
const REST_MS: u32 = 130;
/// Row flag of a body after an impact: it lies on the floor. A ragdoll that
/// starts just above the floor is flung up by it, so the push waits for this,
/// but not longer than `FALL_MS`.
const DOWN: u8 = 2;
const FALL_MS: u32 = 450;
/// A body that waits longer for its push does without.
const LIMP_MS: u32 = 700;
/// The damage follows the push this much later.
const HURT_MS: u32 = 90;

impl Row {
    fn new(role: u8, other: u32, now: u32) -> Row {
        Row { role, flags: 0, val: 0, other, since: now, vec: [0.0; 3], pitch: 0.0, yaw: 0.0 }
    }

    fn read(b: &[u8]) -> Option<Row> {
        if b.len() < 32 {
            return None;
        }
        Some(Row {
            role: b[0],
            flags: b[1],
            val: read_u16_le(b, 2)?,
            other: read_u32_le(b, 4)?,
            since: read_u32_le(b, 8)?,
            vec: [read_f32_le(b, 12)?, read_f32_le(b, 16)?, read_f32_le(b, 20)?],
            pitch: read_f32_le(b, 24)?,
            yaw: read_f32_le(b, 28)?,
        })
    }

    fn write(&self, b: &mut [u8]) {
        b[0] = self.role;
        b[1] = self.flags;
        write_u16_le(b, 2, self.val);
        write_u32_le(b, 4, self.other);
        write_u32_le(b, 8, self.since);
        for i in 0..3 {
            write_f32_le(b, 12 + 4 * i, self.vec[i]);
        }
        write_f32_le(b, 24, self.pitch);
        write_f32_le(b, 28, self.yaw);
    }

    fn bytes(&self) -> [u8; 32] {
        let mut b = [0u8; 32];
        self.write(&mut b);
        b
    }

    fn age(&self, now: u32) -> u32 {
        now.wrapping_sub(self.since)
    }
}

// ------------------------------------------------------------------ maths

fn sqrt(v: f32) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut x = f32::from_bits((v.to_bits() >> 1) + 0x1fbd_1df5);
    for _ in 0..4 {
        x = 0.5 * (x + v / x);
    }
    x
}

fn length(v: [f32; 3]) -> f32 {
    sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The direction of a view. A positive pitch looks down.
fn forward(pitch: f32, yaw: f32) -> [f32; 3] {
    let (sp, cp) = host::sin_cos_deg(pitch);
    let (sy, cy) = host::sin_cos_deg(yaw);
    [cp * cy, cp * sy, -sp]
}

/// The direction from `body` to the place on the floor that the holder `h`
/// looks at, moved by the body's place `aside`. A place nearer than the body itself means straight down.
fn slam(h: &Row, body: [f32; 3], aside: [f32; 3]) -> [f32; 3] {
    let (s, c) = host::sin_cos_deg(h.pitch);
    let far = (EYES * c / s.max(0.1)).max(HOLD_AHEAD);
    let flat = forward(0.0, h.yaw);
    let floor = [h.vec[0] + flat[0] * far + aside[0], h.vec[1] + flat[1] * far + aside[1], h.vec[2] - FEET];
    let way = sub(floor, body);
    let long = length(way).max(1.0);
    way.map(|v| v / long)
}

// ---------------------------------------------------- the game's functions

mod sim {
    use super::*;

    #[link(wasm_import_module = "kjk_sim")]
    unsafe extern "C" {
        fn list_active_combatants(out: *mut CombatantEntry, cap: i32) -> i32;
        fn read_actor_summary(id: i32, out: *mut SimActorSummary) -> i32;
        fn read_combat_sheet(id: i32, out: *mut CombatSheetView) -> i32;
        fn has_power(id: i32, row: i32) -> i32;
        fn read_component(id: i32, comp: i32, out: *mut u8, cap: i32) -> i32;
        fn write_component(id: i32, comp: i32, bytes: *const u8, len: i32) -> i32;
        fn rng_next_u32() -> i32;
        fn read_mod_setting(key: *const u8, len: i32, out: *mut ModSettingHeader, cap: i32) -> i32;
        fn emit_sim_cmd(cmd: *const u8, len: i32) -> i32;
    }

    pub fn combatants(out: &mut [CombatantEntry]) -> usize {
        // SAFETY: the host writes at most `out.len()` entries.
        let n = unsafe { list_active_combatants(out.as_mut_ptr(), out.len() as i32) };
        (n.max(0) as usize).min(out.len())
    }

    pub fn actor(id: u32) -> Option<SimActorSummary> {
        let mut s = SimActorSummary::default();
        // SAFETY: the host writes one summary.
        (unsafe { read_actor_summary(id as i32, &mut s) } > 0).then_some(s)
    }

    pub fn sheet(id: u32) -> Option<CombatSheetView> {
        let mut s = CombatSheetView::default();
        // SAFETY: the host writes one sheet.
        (unsafe { read_combat_sheet(id as i32, &mut s) } > 0).then_some(s)
    }

    pub fn knows(id: u32, row: i32) -> bool {
        // SAFETY: no pointers.
        row >= 0 && unsafe { has_power(id as i32, row) } == 1
    }

    pub fn row(id: u32) -> Option<Row> {
        let mut b = [0u8; 32];
        // SAFETY: the buffer has the size that is passed.
        let n = unsafe { read_component(id as i32, 0, b.as_mut_ptr(), 32) };
        if n == 32 { Row::read(&b) } else { None }
    }

    pub fn set_row(id: u32, row: &Row) -> bool {
        let b = row.bytes();
        // SAFETY: as above.
        unsafe { write_component(id as i32, 0, b.as_ptr(), 32) == 0 }
    }

    /// A number from 0 up to 100.
    pub fn percent_roll() -> f32 {
        // SAFETY: no pointers.
        let n = unsafe { rng_next_u32() } as u32;
        (n % 10_000) as f32 / 100.0
    }

    pub fn setting(key: &str, default: i32) -> i32 {
        let mut h = ModSettingHeader::default();
        // SAFETY: the host writes at most 16 bytes, the size of the header.
        let n = unsafe { read_mod_setting(key.as_ptr(), key.len() as i32, &mut h, 16) };
        if n >= 16 { h.int_or_bits } else { default }
    }

    pub fn emit<T>(cmd: &T) {
        // SAFETY: the commands are plain `repr(C)` data without padding holes.
        unsafe { emit_sim_cmd((cmd as *const T).cast(), size_of::<T>() as i32) };
    }
}

fn hinder(actor: u32, flags: u16, ms: u64) {
    sim::emit(&SimCmdApplyTempRoundMod {
        kind: sim_cmd::APPLY_TEMP_ROUND_MOD,
        flags: flags | temp_mod_flags::DURATION_MS,
        actor,
        expires_ms: ms,
        ..Default::default()
    });
}

/// A lasting effect on the player that changes nothing. The power's script
/// looks for it: an increase of 0 of a skill, the defence or a saving throw
/// says that its first, second or third target is lifted, and a decrease of a
/// skill that all were thrown or let go. Only a script can give the choke,
/// which holds the body and has the pose.
fn sign(actor: u32, modifies: u8, amount: i32) -> EffectCmd {
    EffectCmd {
        amount,
        duration_ms: 400,
        modifies,
        ..EffectCmd::new(CmdKind::AddLasting, actor)
    }
}
/// A skill, the defence and a saving throw.
const SIGNS: [u8; 3] = [10, 1, 2];

fn blow(attacker: u32, target: u32, damage: i32) {
    sim::emit(&SimCmdDealCombatBlow {
        kind: sim_cmd::DEAL_COMBAT_BLOW,
        flags: 0,
        attacker,
        target,
        damage,
        damage_type: 0, // bludgeoning
        outcome: 3,     // an automatic hit
        delivery: 0,
        ..Default::default()
    });
}

/// What the view module shows: 1 lifted, 2 resisted, 3 a shockwave.
#[repr(C)]
struct Told {
    head: SimCmdEmitModNotice,
    actor: u32,
    target: u32,
    chance: u32,
}

fn tell(tag: u16, actor: u32, target: u32, chance: u32) {
    sim::emit(&Told {
        head: SimCmdEmitModNotice {
            kind: sim_cmd::EMIT_MOD_NOTICE,
            seat: NOTICE_SEAT_BROADCAST,
            tag,
            payload_len: 12,
            ..Default::default()
        },
        actor,
        target,
        chance,
    });
}

// -------------------------------------------------------------- the hooks

/// The rows of Force Push, Force Whirlwind and Force Wave, and of the three
/// ranks of Telekinesis.
static mut ROWS: [i32; 6] = [-1; 6];

#[unsafe(no_mangle)]
pub extern "C" fn init_post_load() {
    for (i, n) in kjk_init_numbers().take(6).enumerate() {
        if n >= 0.0 {
            // SAFETY: one thread.
            unsafe { ROWS[i] = n as i32 };
        }
    }
}

/// The rank of Force Push: 0 for none, up to 3 for Force Wave.
fn push_rank(actor: u32) -> usize {
    // SAFETY: one thread, and only `init_post_load` writes it.
    let rows = unsafe { ROWS };
    (0..3).rev().find(|&i| sim::knows(actor, rows[i])).map_or(0, |i| i + 1)
}

/// The chance to lift `target`, in percent. It falls with the vitality that
/// the target has left: grip² / (grip² + vitality²).
fn chance(actor: u32, target: &SimActorSummary, rank: usize) -> Option<f32> {
    let me = sim::sheet(actor)?;
    let them = sim::sheet(target.entity_id)?;
    if them.size >= 5 {
        return Some(0.0); // rancors and krayt dragons stay where they are
    }
    let mods = (i32::from(me.ability_mods[4]) + i32::from(me.ability_mods[5])).max(0);
    let grip = (BASE_GRIP
        + GRIP_PER_LEVEL * f32::from(me.level_total)
        + GRIP_PER_MOD * mods as f32
        + GRIP_PER_RANK * rank as f32)
        * sim::setting("grip_strength", 100).clamp(10, 1000) as f32
        / 100.0;
    let mut health = target.hp.max(100) as f32 / 100.0;
    if them.size == 4 {
        health *= 1.5;
    }
    let c = 100.0 * grip * grip / (grip * grip + health * health);
    Some(c.clamp(LEAST_CHANCE, MOST_CHANCE))
}

fn can_lift(t: &SimActorSummary) -> bool {
    let f = t.actor_flags;
    f & actor_flags::ALIVE != 0
        && f & actor_flags::HOSTILE_TO_PARTY != 0
        && f & (actor_flags::IN_PARTY
            | actor_flags::PLOT
            | actor_flags::IN_CONVERSATION
            | actor_flags::OBJECT_TARGET)
            == 0
        && t.cc_flags & cc::GRIPPED == 0
}

/// Rolls for `body`, which the power's script caught, and lifts it. Returns
/// its number in the script when it is lifted.
fn grab(body: u32, actor: u32, now: u32) -> Option<usize> {
    let caught = sim::row(body).filter(|r| r.role == CAUGHT && r.other == actor)?;
    let mut done = caught;
    done.other = NO_ID;
    sim::set_row(body, &done);
    let (me, them) = (sim::actor(actor)?, sim::actor(body)?);
    if me.actor_flags & actor_flags::ALIVE == 0 {
        return None;
    }
    let tier = usize::from(caught.val >> 4).min(2);
    // The bodies of one cast come one after the other. A later cast does not
    // add to them.
    let mut mine = match sim::row(actor).filter(|r| r.role == HOLDER) {
        Some(h) if h.age(now) > 300 || h.other >= MOST_HELD[tier] => return None,
        Some(h) => h,
        None => {
            let mut h = Row::new(HOLDER, 0, now);
            h.val = push_rank(actor) as u16 | (tier as u16) << 4;
            h.yaw = me.yaw_deg;
            h
        }
    };
    let rank = usize::from(mine.val & 15);
    let odds = if can_lift(&them) { chance(actor, &them, rank).unwrap_or(0.0) } else { 0.0 };
    if sim::percent_roll() >= odds {
        tell(2, actor, body, odds as u32);
        return None;
    }
    let mut held = Row::new(HELD, actor, now);
    held.val = mine.other as u16;
    // Where the body stood, for its place in the row.
    (held.pitch, held.yaw) = (them.pos_m[0], them.pos_m[1]);
    mine.other += 1;
    if !(sim::set_row(actor, &mine) && sim::set_row(body, &held)) {
        return None;
    }
    if held.val == 0 {
        aim_at(actor, body);
    }
    tell(1, actor, body, odds as u32);
    if GRIP_DAMAGE[tier] > 0 {
        let level = sim::sheet(actor).map_or(1, |s| i32::from(s.level_total));
        blow(actor, body, (level * GRIP_DAMAGE[tier] / 100).max(1));
    }
    Some(usize::from(caught.val & 15).min(2))
}

/// Whether `body` flies or landed and still waits for the push that makes it
/// limp, thrown by `actor`.
fn waits(body: u32, actor: u32) -> bool {
    sim::row(body).is_some_and(|r| {
        r.other == actor && (r.role == THROWN || r.role == IMPACT && r.flags & LIMP == 0)
    })
}

/// Makes `body` the target of `actor`. The host lets an action's push reach
/// only the target of the one who acts.
fn aim_at(actor: u32, body: u32) {
    sim::emit(&SimCmdSetFighterTarget {
        kind: sim_cmd::SET_FIGHTER_TARGET,
        flags: 0,
        actor,
        target: body,
    });
}

fn impact(body: u32, hit: Row) {
    let actor = hit.other;
    // Nobody deals this impact again.
    let mut done = hit;
    done.other = NO_ID;
    sim::set_row(body, &done);
    let lost = f32::from(hit.val);
    if lost < SOFT_IMPACT {
        return;
    }
    let rank = push_rank(actor);
    let damage = (lost / UNITS_PER_M * DAMAGE_PER_MPS[rank]) as i32 + 2;
    let Some(at) = sim::actor(body) else { return };
    blow(actor, body, damage);
    let wave = hit.flags & WAVE != 0;
    let mut list = [CombatantEntry::default(); 96];
    let n = sim::combatants(&mut list);
    if wave {
        tell(3, actor, body, 0);
        // One throw makes one shockwave, however many bodies land.
        for entry in &list[..n] {
            if let Some(mut r) = sim::row(entry.entity_id)
                && r.other == actor
                && r.role != HOLDER
                && r.flags & WAVE != 0
            {
                r.flags &= !WAVE;
                r.flags |= QUIET;
                sim::set_row(entry.entity_id, &r);
            }
        }
    }
    if hit.flags & QUIET != 0 {
        return;
    }
    // Whoever stands where the body lands goes down too (bowling). The
    // shockwave reaches further, and each enemy has the same chance against it
    // as against the grip.
    let reach = if wave { WAVE_M } else { SPLASH_M };
    for entry in &list[..n] {
        let id = entry.entity_id;
        if id == body || entry.side_flags & combatant_flags::HOSTILE == 0 {
            continue;
        }
        // Not the other bodies in the air.
        if sim::row(id).is_some_and(|r| r.other == actor && (HELD..=IMPACT).contains(&r.role)) {
            continue;
        }
        let Some(them) = sim::actor(id) else { continue };
        let far = length(sub(them.pos_m, at.pos_m));
        if !can_lift(&them) || far > reach {
            continue;
        }
        if wave {
            let odds = chance(actor, &them, rank).unwrap_or(0.0);
            if sim::percent_roll() < odds {
                hinder(id, temp_mod_flags::KNOCKDOWN, WAVE_DOWN_MS);
            } else {
                sim::emit(&SimCmdEmitFloatingFeedback {
                    kind: sim_cmd::EMIT_FLOATING_FEEDBACK,
                    entity: id,
                    feedback_kind: feedback_kind::RESISTED,
                    ..Default::default()
                });
            }
            let part = WAVE_DAMAGE * (1.0 - (1.0 - WAVE_EDGE) * far / WAVE_M);
            blow(actor, id, ((damage as f32 * part) as i32).max(1));
        } else {
            hinder(id, temp_mod_flags::KNOCKDOWN, 700);
            blow(actor, id, damage / 2);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kjk_on_action(i: *const u8, il: u32, o: *mut u8, ol: u32) -> i32 {
    // SAFETY: the host's own arguments.
    let Some(mut call) = (unsafe { action_call(i, il, o, ol) }) else { return 1 };
    let ctx = *call.ctx();
    let Some(body) = read_u32_le(call.payload(), 0) else { return call.finish() };
    match ctx.tag {
        1 => {
            if let Some(number) = grab(body, ctx.actor, ctx.now_ms as u32) {
                call.out_mut().push(sign(ctx.actor, SIGNS[number], 0));
            }
        }
        // The game draws a pushed body as a ragdoll until it gets up. It never
        // carries a ragdoll through the air, so the push waits for the impact.
        // The damage comes a moment later. A body that dies limp stays limp,
        // but a push at the moment of death throws the corpse up again, because
        // `kjk_move_tick` does not run for the dead.
        2 => {
            if let Some(mut r) = sim::row(body).filter(|r| r.role == IMPACT && r.other == ctx.actor) {
                let now = ctx.now_ms as u32;
                if r.flags & LIMP != 0 {
                    // `pitch` is the time when it went limp.
                    if r.age(now) as f32 >= r.pitch + HURT_MS as f32 {
                        impact(body, r);
                    }
                } else if r.age(now) > LIMP_MS
                    || ctx.target == body
                        && r.age(now) >= REST_MS
                        && (r.flags & DOWN != 0 || r.age(now) > FALL_MS)
                {
                    r.flags |= LIMP;
                    r.pitch = r.age(now) as f32;
                    sim::set_row(body, &r);
                    if ctx.target == body {
                        call.out_mut().push(EffectCmd::new(CmdKind::Push, body));
                    }
                } else if ctx.target != body && !waits(ctx.target, ctx.actor) {
                    aim_at(ctx.actor, body);
                }
            }
        }
        // The push at the impact reaches only the target of the one who acts,
        // so a flying body has to be the thrower's target.
        3 => {
            if let Some(mut r) = sim::row(body).filter(|r| r.role == THROWN && r.other == ctx.actor) {
                if sim::actor(body).is_none_or(|a| a.actor_flags & actor_flags::ALIVE == 0) {
                    // The grip or somebody else killed it: the corpse falls.
                    r.role = IMPACT;
                    r.other = NO_ID;
                    sim::set_row(body, &r);
                    call.out_mut().push(sign(ctx.actor, SIGNS[0], -1));
                    return call.finish();
                }
                if !waits(ctx.target, ctx.actor) {
                    aim_at(ctx.actor, body);
                }
                if r.flags & TOLD == 0 {
                    r.flags |= TOLD;
                    sim::set_row(body, &r);
                    call.out_mut().push(sign(ctx.actor, SIGNS[0], -1));
                    hinder(body, temp_mod_flags::KNOCKDOWN, DOWN_MS);
                }
            }
        }
        _ => {}
    }
    call.finish()
}

#[unsafe(no_mangle)]
pub extern "C" fn kjk_on_damage(i: *const u8, il: u32, o: *mut u8, ol: u32) -> i32 {
    // SAFETY: the host's own arguments.
    let Some(mut call) = (unsafe { damage_call(i, il, o, ol) }) else { return 1 };
    let ctx = *call.ctx();
    // SAFETY: one thread, and only `init_post_load` writes it.
    let rows = unsafe { ROWS };
    let tier = (0..3).find(|&t| rows[3 + t] == i32::from(ctx.spell));
    let Some(tier) = tier.filter(|_| ctx.source == SourceKind::Script) else {
        return call.finish();
    };
    let busy = call.comp(ctx.target, 0).is_some();
    call.out_mut().scale_permille = 0;
    let mut trailer = call.finish_with_trailer();
    if !busy {
        // The script counts its targets with the points of the blows.
        let mut row = Row::new(CAUGHT, ctx.attacker, ctx.now_ms as u32);
        row.val = (ctx.damage.clamp(1, 3) - 1) as u16 | (tier as u16) << 4;
        trailer.set_comp(0, &row.bytes());
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn kjk_component_tick(i: *const u8, il: u32, o: *mut u8, ol: u32) -> i32 {
    // SAFETY: the host's own arguments.
    let Some(mut call) = (unsafe { component_tick_call(i, il, o, ol) }) else { return 1 };
    let now = call.step().now_ms as u32;
    let dt = call.step().dt_ms as i32;

    // Who holds whom, and from where.
    let mut holders = [(0u32, Row::new(0, NO_ID, 0)); 8];
    let mut held = [(0u32, 0u32, [0.0f32; 2]); 24];
    let (mut n, mut m) = (0, 0);
    call.for_each_row(|id, b, _, _, _| {
        if let Some(r) = Row::read(b) {
            if r.role == HOLDER && n < holders.len() {
                holders[n] = (id, r);
                n += 1;
            } else if r.role == HELD && r.flags & ASKED == 0 && m < held.len() {
                held[m] = (id, r.other, [r.pitch, r.yaw]);
                m += 1;
            }
        }
    });

    call.for_each_row(|id, b, _, remove, delta| {
        let Some(mut r) = Row::read(b) else {
            *remove = true;
            return;
        };
        match r.role {
            HOLDER => {
                delta.force_points -= DRAIN_FP_PER_S[usize::from(r.val >> 4).min(2)] * 100 * dt / 1000;
                // The first steps pass before the body has answered.
                let there = held[..m].iter().any(|&(_, by, _)| by == id);
                if r.flags & THROW != 0 {
                    r = Row::new(THREW, NO_ID, now);
                } else if r.flags & LET_GO != 0
                    || r.age(now) > HOLD_MS
                    || (r.age(now) > 100 && !there)
                {
                    *remove = true;
                }
                r.write(b);
            }
            HELD => {
                let holder = holders[..n]
                    .iter()
                    .find(|(by, h)| *by == r.other && r.since.wrapping_sub(h.since) < 1000);
                // The bodies take their places in the order in which they stand
                // beside each other, so that none has to pass another.
                if let Some((_, h)) = holder
                    && r.age(now) < SORT_MS
                {
                    let (sy, cy) = host::sin_cos_deg(h.yaw);
                    let along = |at: [f32; 2]| cy * at[1] - sy * at[0];
                    let same = || held[..m].iter().filter(|b| b.1 == r.other);
                    if let Some(own) = same().find(|b| b.0 == id).map(|b| along(b.2)) {
                        let before = same().filter(|b| {
                            let its = along(b.2);
                            its < own || its == own && b.0 < id
                        });
                        r.val = before.count() as u16;
                    }
                }
                // Where the body hangs beside the middle of the row.
                let aside = holder.map_or([0.0; 3], |(_, h)| {
                    let (sy, cy) = host::sin_cos_deg(h.yaw);
                    let place = f32::from(r.val) - (h.other.max(1) - 1) as f32 / 2.0;
                    [-sy * place * HOLD_APART, cy * place * HOLD_APART, 0.0]
                });
                let over = r.age(now) > HOLD_MS || r.flags & ASKED != 0 && r.age(now) > 100;
                match holder {
                    Some((_, h)) if h.flags & THROW != 0 => {
                        let speed = THROW_SPEED[usize::from(h.val & 15).min(3)];
                        let slams = h.pitch > SLAM_DEG;
                        let way = if slams {
                            slam(h, r.vec, aside)
                        } else {
                            // The camera mostly looks a little down, which is
                            // not meant as an aim.
                            forward(h.pitch.clamp(-60.0, -LOFT_DEG), h.yaw)
                        };
                        let by = r.other;
                        r = Row::new(THROWN, by, now);
                        r.vec = way.map(|v| v * speed);
                        r.flags = LAUNCH;
                        if slams {
                            // The floor a slam should reach: the holder's.
                            r.val = h.vec[2] as i16 as u16;
                            r.flags |= SLAMS;
                        }
                        if slams && h.val >> 4 >= 2 {
                            r.flags |= WAVE;
                        }
                    }
                    Some((_, h)) if h.flags & LET_GO == 0 && !over => {
                        if h.flags & PLACED != 0 {
                            // Not into the floor, and not ever higher when the camera
                            // follows the body.
                            let way = forward(h.pitch.clamp(-20.0, 0.0), h.yaw);
                            for a in 0..3 {
                                r.vec[a] = h.vec[a] + way[a] * HOLD_AHEAD + aside[a];
                            }
                            r.vec[2] += HOLD_UP;
                            r.flags |= PLACED;
                        }
                        r.flags |= ASKED;
                    }
                    _ => {
                        // Let go: the body falls from where it is.
                        let by = r.other;
                        r = Row::new(THROWN, by, now);
                        r.flags = LAUNCH;
                    }
                }
                r.write(b);
            }
            THROWN => *remove = r.age(now) > 6000,
            IMPACT => *remove = r.age(now) > if r.other == NO_ID { 350 } else { 1000 },
            THREW => *remove = r.age(now) > THROW_POSE_MS,
            CAUGHT => *remove = r.other == NO_ID || r.age(now) > 1000,
            _ => *remove = true,
        }
    });
    0
}

/// Indexes of Jedi Academy's animations in kjk's list.
const ANIM_PUSH: u16 = 67;
const ANIM_GRIP: u16 = 69;
const ANIM_CHOKE: u16 = 71;
const ANIM_TUMBLE: u16 = 602;

/// The attack button's bit in `MotionCtx::buttons`.
const ATTACK: u16 = 1;

#[unsafe(no_mangle)]
pub extern "C" fn kjk_move_tick(i: *const u8, il: u32, o: *mut u8, ol: u32) -> i32 {
    // SAFETY: the host's own arguments.
    let Some(mut call) = (unsafe { motion_call(i, il, o, ol) }) else { return 1 };
    let ctx = *call.ctx();
    let now = ctx.now_ms as u32;
    let Some(mut r) = call.comp(0).and_then(Row::read) else { return call.finish() };
    match r.role {
        HOLDER => {
            r.vec = ctx.origin;
            r.pitch = if ctx.view[0] > 180.0 { ctx.view[0] - 360.0 } else { ctx.view[0] };
            r.yaw = ctx.view[1];
            r.flags |= PLACED;
            if ctx.buttons & ATTACK == 0 {
                r.flags |= READY;
            } else if r.flags & READY != 0 {
                r.flags |= THROW;
            }
            if ctx.is_incapacitated() || (r.age(now) > 100 && ctx.fp < 100) {
                r.flags |= LET_GO;
            }
            let out = call.out_mut();
            out.set_torso_anim(ANIM_GRIP);
            out.max_speed_permille = 600;
            call.write_comp(0, &r.bytes());
        }
        THREW => {
            call.out_mut().set_torso_anim(ANIM_PUSH);
        }
        HELD => {
            r.flags &= !ASKED;
            let out = call.out_mut();
            out.gravity_permille = 0;
            out.air_accel_permille = 0;
            out.set_flag(
                mof::LEAVE_GROUND
                    | mof::SUPPRESS_FORCE_JUMP
                    | mof::SUPPRESS_FALL_HOLD
                    | mof::SUPPRESS_FALL_EVENT
                    | mof::SUPPRESS_FOOTSTEPS,
            )
            .set_legs_anim(ANIM_CHOKE)
            .set_torso_anim(ANIM_CHOKE);
            if r.flags & PLACED != 0 {
                let mut want = sub(r.vec, ctx.origin).map(|v| v * 7.0);
                let fast = length(want);
                if fast > 700.0 {
                    want = want.map(|v| v * 700.0 / fast);
                }
                out.impulse = sub(want, ctx.velocity);
            }
            call.write_comp(0, &r.bytes());
        }
        THROWN => {
            let at = [ctx.origin[0], ctx.origin[1]];
            let dt = ctx.dt_ms.max(1) as f32 / 1000.0;
            let slid = r.flags & SLIDES != 0;
            let speed = if slid { r.pitch } else { length(r.vec) };
            let mut stopped = false;
            if r.flags & LAUNCH != 0 {
                r.flags &= !LAUNCH;
            } else {
                // The body met something when it did not get as far as its own
                // velocity takes it.
                let level = sqrt(r.vec[0] * r.vec[0] + r.vec[1] * r.vec[1]);
                let gone = length([at[0] - r.pitch, at[1] - r.yaw, 0.0]);
                stopped = !slid && r.age(now) > 30 && level > 100.0 && gone < 0.4 * level * dt;
                r.vec[2] -= THROW_GRAVITY * dt;
            }
            let mut landed = ctx.is_grounded() && r.age(now) > 60 && r.vec[2] <= 0.0;
            // A slam that comes down on somebody's head goes on to the floor.
            let above = r.flags & SLAMS != 0
                && ctx.origin[2] > f32::from(r.val as i16) + ON_TOP;
            if above && (landed || stopped && ctx.is_grounded()) {
                if !slid {
                    let level = length([r.vec[0], r.vec[1], 0.0]).max(1.0);
                    r.vec = [
                        r.vec[0] / level * SLIDE_SPEED,
                        r.vec[1] / level * SLIDE_SPEED,
                        -40.0,
                    ];
                    r.pitch = speed;
                    r.flags |= SLIDES;
                    r.since = now;
                    stopped = false;
                    landed = false;
                } else if r.age(now) < SLIDE_MS {
                    landed = false;
                }
            }
            let out = call.out_mut();
            out.gravity_permille = 0;
            out.air_accel_permille = 0;
            out.set_flag(
                mof::SUPPRESS_FORCE_JUMP | mof::SUPPRESS_FALL_HOLD | mof::SUPPRESS_FALL_EVENT,
            )
            .set_legs_anim(ANIM_TUMBLE)
            .set_torso_anim(ANIM_TUMBLE);
            if stopped || landed {
                r.role = IMPACT;
                r.flags &= WAVE | QUIET;
                r.val = speed.min(2000.0) as u16;
                r.since = now;
                let level = length([r.vec[0], r.vec[1], 0.0]).max(1.0);
                let keep = if stopped {
                    -REBOUND.min(MOST_REBOUND / level)
                } else {
                    SKID.min(MOST_SKID / level)
                };
                r.vec = [r.vec[0] * keep, r.vec[1] * keep, 0.0];
                out.impulse = sub(r.vec, ctx.velocity);
            } else {
                out.set_flag(mof::LEAVE_GROUND);
                out.impulse = sub(r.vec, ctx.velocity);
                if r.flags & SLIDES == 0 {
                    r.pitch = at[0];
                    r.yaw = at[1];
                }
            }
            call.write_comp(0, &r.bytes());
        }
        IMPACT => {
            // It skids to a stop. This also undoes the shove of the push that
            // makes it limp.
            let left = (1.0 - r.age(now) as f32 / SKID_MS).max(0.0);
            let out = call.out_mut();
            out.impulse = [
                r.vec[0] * left - ctx.velocity[0],
                r.vec[1] * left - ctx.velocity[1],
                (-ctx.velocity[2]).min(0.0),
            ];
            // The knockdown's own pose reaches into the floor, which would
            // fling the ragdoll up.
            if r.flags & LIMP == 0 {
                out.set_legs_anim(ANIM_CHOKE).set_torso_anim(ANIM_CHOKE);
            }
            if ctx.is_grounded() && r.flags & DOWN == 0 {
                r.flags |= DOWN;
                call.write_comp(0, &r.bytes());
            }
        }
        _ => {}
    }
    call.finish()
}
