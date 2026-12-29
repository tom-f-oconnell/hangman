# Ordering from JLCPCB

The P1 board can be fabricated and mostly assembled by [JLCPCB](https://jlcpcb.com/). Every part
that JLCPCB places is on the front of the board, so its cheaper single-sided Economic assembly
service is enough. Parts were picked from JLCPCB's Basic library where possible because each
Extended part type adds a loading fee to the order.

Stock and library status change often, so check both before ordering.

## Parts placed by JLCPCB

The LCSC part number of each of these parts is stored in the `LCSC` field of its schematic symbol.

| Reference  | Value                 | LCSC part | Library  |
|------------|-----------------------|-----------|----------|
| C1, C2     | 10pF C0G              | C1634     | Basic    |
| C3, C7     | 10nF C0G              | C85973    | Extended |
| C4, C5, C6 | 0.1uF X7R             | C14663    | Basic    |
| C8-C10     | 10uF X5R              | C15850    | Basic    |
| R1, R2     | 100                   | C22775    | Basic    |
| R3, R9     | 49.9k                 | C23184    | Basic    |
| R4-R7      | 47                    | C23182    | Basic    |
| R8         | 1k                    | C17513    | Basic    |
| D1         | Red LED               | C2286     | Basic    |
| Q1         | AO3401A               | C15127    | Basic    |
| U2         | ADS1230IPWR           | C58052    | Extended |
| Y1         | 32.768kHz, 7pF, 20ppm | C97604    | Extended |

A few of these differ from the parts that the P1.0 boards were built with (see the parts list in
[issue #4](https://github.com/kesyog/hangman/issues/4)):

- Q1 is an AO3401A instead of an SSM3J378R, which JLCPCB barely stocks. Both are P-channel FETs in a
  SOT-23 package with the same pinout, and the AO3401A's on-resistance is specified down to a 2.5V
  gate drive.
- R8 is 1k instead of 100 ohms. That sets the current through the LED (D1) to about 1mA, which an
  nRF52832 pin can sink at its default drive strength.
- C6 is an X7R capacitor instead of a C0G one. See the note next to it in the schematic.

## Parts to solder by hand

| Reference | Part                           | Notes                                      |
|-----------|--------------------------------|--------------------------------------------|
| U1        | Fanstel BT832                  | Not stocked by LCSC at the time of writing |
| SW1, SW2  | 6x6mm tactile switch, 7mm tall | On the back of the board                   |
| J2        | 2x5 1.27mm SMD header          | LCSC C41376037 if JLCPCB should place it   |
| J4        | JST S4B-PH-K-S                 | Optional, see below                        |

The parts list in issue #4 has DigiKey part numbers for the switches and J2.

All of the signals that the board uses are on the 16 pads along the edges of the BT832. The pads
underneath the module are either extra ground connections or unused.

## Optional load cell connector (J4)

J4 is a footprint for a 4-pin JST PH side-entry header. It's wired in parallel with the solder
holes of J1 so that the load cell can be unplugged from the board. Leave it empty to solder the
wires to J1 as before.

This position for the header hasn't been test-fitted in a scale housing yet. Check that there's
room for the header, the plug, and the wires leaving it before soldering it in.

- The header is 4.8mm tall and the plug goes in from the edge of the board next to J1. The
  footprint is drawn on the back of the board, but the header can be soldered to either side.
- There's no pin for the cable shield and the plug sits over the `SHIELD` pad. Connect the shield
  to E- along with the black wire instead.

Each hole is labeled on both sides of the board:

| J4 pin | Label | Signal                | Load cell wire         |
|--------|-------|-----------------------|------------------------|
| 1      | A-    | Signal -              | White                  |
| 2      | A+    | Signal +              | Green or blue          |
| 3      | E-    | Excitation - (ground) | Black, plus the shield |
| 4      | E+    | Excitation +          | Red                    |

Pin 1 is the pad with square corners. A header on the front of the board sits the other way around
from one on the back, so go by the labels rather than by any pin 1 mark on the header.

The easiest way to put a plug on the load cell is to splice a ready-made cable onto its wires:

| Part            | Part number                                        | DigiKey      | LCSC    |
|-----------------|----------------------------------------------------|--------------|---------|
| Header          | JST S4B-PH-K-S(LF)(SN)                             | 455-1721-ND  | C157926 |
| Cable with plug | Adafruit 5088 (JST PH compatible plug/socket pair) | 1528-5088-ND |         |

- Only the half of the cable pair that plugs into the header is needed.
- Don't go by the colors of the cable's wires, which may not line up with the load cell's. Solder
  the header to the board and plug the cable in, then match each of its wires to the label next to
  the hole that it lines up with.
- Stagger the splices and cover each one with heat-shrink tubing that reaches well past the solder
  on both sides, so that the wires can't flex at the joint.
- If there's no room for the header, the pair can be used without it: solder the wires of one half
  to J1 and splice the other half onto the load cell wires.

Alternatively, crimp a plug directly onto the load cell wires:

| Part                  | Part number        | DigiKey       | LCSC    |
|-----------------------|--------------------|---------------|---------|
| Plug housing          | JST PHR-4          | 455-1164-ND   | C111514 |
| Contact for 24-30 AWG | JST SPH-002T-P0.5S | 455-1127-1-ND | C111515 |
| Contact for 28-32 AWG | JST SPH-004T-P0.5S | 455-1318-1-ND | C160351 |

Pick the contact by the insulation diameter of the load cell's wires: 0.9-1.5mm for the SPH-002T
and 0.5-0.9mm for the SPH-004T. An inexpensive ratcheting crimp tool for small open-barrel contacts
such as the IWISS IWS-3220M covers both, as does the Engineer PA-09.

## Fabrication files

- Plot the copper, paste, silkscreen, and solder mask layers for both sides along with `Edge.Cuts`,
  and generate the drill files.
- The `Hangman!` text on the back of the board uses the Abydos font. If that font isn't installed,
  KiCad 7 plots the text in a substitute font that overlaps the drawing next to it, so check the
  back silkscreen in a gerber viewer.
- The `JLCJLCJLCJLC` text on the front silkscreen marks where JLCPCB should print its order number.
  Pick the option to specify the position of the order number when ordering.
- Only list the parts from the first table in the BOM and placement files.
- JLCPCB's part rotations don't match KiCad's for every package. Starting from KiCad's footprint
  position file, add 180 degrees to Q1 and 270 degrees to U2. Check the orientation of Q1, U2, and
  D1 in JLCPCB's placement preview either way.
