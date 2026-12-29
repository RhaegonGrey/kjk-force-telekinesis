# Force Telekinesis

A mod for [kjk](https://github.com/kjk-engine/kjk) and KOTOR 1. Lift enemies
with the Force, carry them in front of you, and throw them.

Telekinesis is a Force power like the others, with three ranks. Pick it at a
level-up and use it from the action bar or the power wheel.

| Rank | From level | Force points | Lifts | Grip damage |
|---|---|---|---|---|
| Telekinesis | 6 | 20, then 8 per second | 1 enemy | none |
| Improved Telekinesis | 12 | 30, then 10 per second | up to 2 | your level |
| Master Telekinesis | 18 | 40, then 12 per second | up to 3 | 1.5 times your level |

Each rank needs the one before it. A slam with Master Telekinesis also makes a
shockwave.

## Install

You need kjk with KOTOR 1 set up in it. The mod was made and tested with kjk 0.26.0.

1. Download `force-telekinesis-0.3.0.zip` from the
   [newest release](https://github.com/RhaegonGrey/kjk-force-telekinesis/releases/latest).
   Do not unpack it.
2. Close the game, and add the file on the mods page of the kjk launcher.
   Or use the command line:

   ```sh
   kjk mod add --game k1 path/to/force-telekinesis-0.3.0.zip
   ```

3. Check that the mod is turned on in your KOTOR 1 profile
   (`kjk mod list --game k1`), and start the game.

The ZIP file from **Code**, **Download ZIP** works the same way. Do not pack the mod
as a `.kjkmod` file: kjk 0.26.0 cannot start the mod from one.

To update, add the newer file in the same way. It replaces the old version.
To turn the mod off, use the launcher or `kjk mod disable force-telekinesis`.

## Use

- Look at an enemy and use the power to lift it. Improved and Master
  Telekinesis also take enemies within 5 meters of the first.
- Turn to carry them. You can hold them for 4 seconds at most.
- Attack while they are in the air to throw them where you look. An attack that
  began before the lift does not throw.
- Look down (15 degrees or more) when you throw to slam them into the floor.
- The bodies go limp at the impact. Enemies that live get up again.

## Balance

The chance to lift an enemy is grip² / (grip² + vitality²), from 3% to 95%.
Vitality is what the enemy has left, so a wounded enemy is easier to lift. Each
enemy has its own roll.

grip = 20 + 7 per level + 4 per point of Wisdom and Charisma modifier
+ 15 for Force Push, 30 for Whirlwind or 45 for Wave

- A try costs its Force points also when the enemy resists.
- Large creatures count as having half again as much vitality. Huge ones,
  plot characters and party members cannot be lifted.

The setting "Telekinesis strength (%)" changes the grip.

The damage of a throw depends on the speed of the impact. Enemies close to the
impact fall down and take half of it.

The shockwave of Master Telekinesis reaches 6 meters instead. It does 75% of the
damage of the slam at the center and half of that at the edge, to every enemy
that was not lifted. Each of them rolls with the same chance as against the
grip, and falls down or stays on its feet.

## Known limits

- The game does not let a ragdoll hang in the air: it always falls. So a lifted
  enemy shows a choking pose, a thrown one tumbles, and the ragdoll starts at
  the impact.
- The power chart shows Master Telekinesis in a row of its own, below the first
  two ranks.
- Not tested in co-op.

## Building

The built modules are in the repository. After a change of the code,
`kjk mod build .` builds both again. It needs Rust. The numbers for the balance
are at the top of `wasm/src/lib.rs`.
