# Force Telekinesis

A mod for [kjk](https://github.com/kjk-engine/kjk), for KOTOR 1 and KOTOR 2. Lift enemies
with the Force, carry them in front of you, and throw them.

![A Jedi on Tatooine holds an enemy in the air with Telekinesis](docs/telekinesis.jpg)

Telekinesis is a Force power like the others, with three ranks. Pick it at a
level-up and use it from the action bar or the power wheel.

| Rank | From level | Force points | Lifts | Grip damage |
|---|---|---|---|---|
| Telekinesis | 6 | 20, then 8 per second | 1 enemy | none |
| Improved Telekinesis | 12 | 30, then 10 per second | up to 2 | 0.75 times your level |
| Master Telekinesis | 18 | 40, then 12 per second | up to 3 | 1.25 times your level |

Each rank needs the one before it. A slam with Master Telekinesis also makes a
shockwave.

## Install

You need kjk with the game set up in it. The mod was made and tested with kjk 0.26.0.
Each game has its own file, and you can install both. Get them from the
[newest release](https://github.com/RhaegonGrey/kjk-force-telekinesis/releases/latest),
and do not unpack them.

### KOTOR 1

1. Download `force-telekinesis-0.3.1.zip`.
2. Close the game, and add the file to KOTOR 1 on the mods page of the kjk launcher.
   Or use the command line:

   ```sh
   kjk mod add --game k1 path/to/force-telekinesis-0.3.1.zip
   ```

3. Check that the mod is turned on in your KOTOR 1 profile
   (`kjk mod list --game k1`), and start the game.

### KOTOR 2

1. Download `force-telekinesis-kotor2-0.3.1.zip`.
2. Close the game, and add the file to KOTOR 2 on the mods page of the kjk launcher.
   Or use the command line:

   ```sh
   kjk mod add --game tsl path/to/force-telekinesis-kotor2-0.3.1.zip
   ```

3. Check that the mod is turned on in your KOTOR 2 profile
   (`kjk mod list --game tsl`), and start the game.

### Update or turn off

To update, add the newer file in the same way. It replaces the old version. To turn
the mod off, use the launcher, or `kjk mod disable force-telekinesis --game k1` and
`kjk mod disable force-telekinesis-tsl --game tsl`.

The ZIP file from **Code**, **Download ZIP** has only the KOTOR 1 version. Do not pack
the mod as a `.kjkmod` file: kjk 0.26.0 cannot start the mod from one.

## How it works

1. **Lift.** Look at an enemy and use the power. The game rolls whether the grip
   works, and shows the chance on the screen ("Telekinesis (95%)" in the picture).
   The less health the enemy has left, the better the chance. An enemy that
   resists stays on its feet, and the Force points are spent.
2. **Carry.** A lifted enemy hangs choking in front of you and cannot act. Turn to
   carry it. You walk slower, and the hold takes Force points every second. It
   ends after 4 seconds, when the points run out, or when you are stunned or
   knocked down.
3. **Throw.** Attack while the enemy is in the air to throw it where you look. An
   attack that began before the lift does not throw. The harder it hits a wall or
   the floor, the more damage it takes. Enemies close to the impact fall down and
   are hurt too.
4. **Slam.** Look down (15 degrees or more) when you attack to slam the enemy into
   the floor.
5. **Impact.** The body goes limp where it lands. An enemy that lives gets up again.

The higher ranks add to this:

- **Improved Telekinesis** also lifts a second enemy within 5 meters of the first,
  and the grip hurts each enemy it lifts. You throw both at once.
- **Master Telekinesis** lifts up to three. Its slam makes a shockwave that hurts
  every other enemy within 6 meters, and each of them must resist or fall down.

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
- The first two ranks use two rows of `spells.2da` that the game left empty (39
  and 5). Another mod that uses the same rows does not work with this one.
- Not tested in co-op.

## Building

The built modules are in the repository. After a change of the code,
`kjk mod build .` builds both again. It needs Rust. The numbers for the balance
are at the top of `wasm/src/lib.rs`. The KOTOR 2 version is in the folder `kotor2`.
