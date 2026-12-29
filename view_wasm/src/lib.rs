//! Force Telekinesis, the part that the player sees: the glow around the
//! body, the text with the chance, and the report of an impact.
#![no_std]

use core::panic::PanicInfo;

use mod_abi::view::{VIEW_ABI_VERSION_V1, host};
use mod_abi::{NO_ID, read_u32_le};

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

const HELD: u8 = 2;
const THROWN: u8 = 3;
const IMPACT: u8 = 4;
const CAUGHT: u8 = 6;
const BLUE: [f32; 3] = [0.45, 0.7, 1.0];

/// `VFX_FNF_FORCE_WAVE` in visualeffects.2da.
const WAVE_VISUAL: u16 = 3001;
/// The reach of the shockwave (`WAVE_M` in the other module), and how long
/// its ring takes to get there.
const WAVE_M: f32 = 6.0;
const WAVE_MS: u64 = 300;
const RING: [[f32; 2]; 16] = [
    [1.000, 0.000], [0.924, 0.383], [0.707, 0.707], [0.383, 0.924],
    [0.000, 1.000], [-0.383, 0.924], [-0.707, 0.707], [-0.924, 0.383],
    [-1.000, 0.000], [-0.924, -0.383], [-0.707, -0.707], [-0.383, -0.924],
    [-0.000, -1.000], [0.383, -0.924], [0.707, -0.707], [0.924, -0.383],
];

static mut WAVE: (u64, [f32; 3]) = (0, [0.0; 3]);
static mut COMPS: [u8; 4096] = [0; 4096];
static mut NOTICES: [u8; 512] = [0; 512];
static mut TEXT_UNTIL: u64 = 0;

#[unsafe(no_mangle)]
pub extern "C" fn kjk_view_abi_version() -> i32 {
    VIEW_ABI_VERSION_V1
}

#[unsafe(no_mangle)]
pub extern "C" fn kjk_view_init() {}

/// Puts `head` and the chance into `buf`, such as "RESISTED (37%)".
fn say<'a>(buf: &'a mut [u8; 40], head: &str, chance: u32) -> &'a str {
    let mut n = 0;
    let mut put = |bytes: &[u8]| {
        for &b in bytes {
            if n < 40 {
                buf[n] = b;
                n += 1;
            }
        }
    };
    put(head.as_bytes());
    put(b" (");
    if chance >= 100 {
        put(b"100");
    } else {
        if chance >= 10 {
            put(&[b'0' + (chance / 10) as u8]);
        }
        put(&[b'0' + (chance % 10) as u8]);
    }
    put(b"%)");
    core::str::from_utf8(&buf[..n]).unwrap_or("")
}

#[unsafe(no_mangle)]
pub extern "C" fn kjk_view_frame() {
    let Some(info) = host::read_frame_info_checked() else { return };
    let me = info.own_entity_id().unwrap_or(NO_ID);

    // SAFETY: a view module has one thread.
    let notices = unsafe { &mut *core::ptr::addr_of_mut!(NOTICES) };
    host::for_each_notice(notices, |_, tag, data| {
        let (Some(actor), Some(chance)) = (read_u32_le(data, 0), read_u32_le(data, 8)) else {
            return;
        };
        if tag == 3 {
            // The shockwave: the game's own Force Wave, with its sound.
            if let Some(e) = read_u32_le(data, 4).and_then(host::read_entity_by_id_checked) {
                host::emit_visual_at(WAVE_VISUAL, None, e.pos);
                host::emit_light([e.pos[0], e.pos[1], e.pos[2] + 0.5], BLUE, 4.0, 7.0, 350);
                // SAFETY: one thread.
                unsafe { WAVE = (info.view_ms, e.pos) };
            }
            return;
        }
        if actor != me {
            return;
        }
        let mut buf = [0u8; 40];
        let (text, color) = match tag {
            1 => (say(&mut buf, "TELEKINESIS", chance), BLUE),
            2 => (say(&mut buf, "RESISTED", chance), [0.95, 0.35, 0.25]),
            _ => return,
        };
        host::set_bus_str("text", text);
        host::set_bus_color("color", color);
        // SAFETY: one thread.
        unsafe { TEXT_UNTIL = info.view_ms + 1800 };
    });
    // A ring of dust runs out to the reach of the shockwave.
    // SAFETY: one thread.
    let (since, at) = unsafe { WAVE };
    let age = info.view_ms.saturating_sub(since);
    if since > 0 && age < WAVE_MS {
        let far = 0.5 + (WAVE_M - 0.5) * age as f32 / WAVE_MS as f32;
        for [x, y] in RING {
            let pos = [at[0] + x * far, at[1] + y * far, at[2] + 0.1];
            host::emit_particle_burst(pos, [x * 0.7, y * 0.7, 0.7], [0.75, 0.8, 0.9], 2, 0.3, 350);
        }
    }
    // SAFETY: one thread.
    host::set_bus_bool("visible", info.view_ms < unsafe { TEXT_UNTIL });

    // SAFETY: one thread.
    let comps = unsafe { &mut *core::ptr::addr_of_mut!(COMPS) };
    host::for_each_component(0, comps, |body, row| {
        let (Some(&role), Some(by)) = (row.first(), read_u32_le(row, 4)) else { return };
        if role == CAUGHT && by != NO_ID {
            host::send_input(0, "tk_grab", &body.to_le_bytes());
        } else if role == IMPACT && by != NO_ID {
            host::send_input(0, "tk_impact", &body.to_le_bytes());
        } else if role == THROWN {
            host::send_input(0, "tk_aim", &body.to_le_bytes());
        }
        if (role == HELD || role == THROWN || role == IMPACT)
            && let Some(e) = host::read_entity_by_id_checked(body)
        {
            if role == HELD {
                host::emit_glow(body, BLUE, 0.5, 80);
                host::emit_light([e.pos[0], e.pos[1], e.pos[2] + 0.4], BLUE, 1.6, 3.0, 80);
            } else if role == IMPACT {
                host::emit_particle_burst(e.pos, [0.0, 0.0, 1.0], [0.8, 0.75, 0.65], 14, 0.7, 300);
            }
        }
    });
}
