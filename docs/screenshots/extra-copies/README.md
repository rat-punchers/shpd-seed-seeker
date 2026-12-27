# Let a spare wand meet an upgrade requirement

[Import the example query](query.json) or build it in the editor. On the web,
choose **Advanced** first.

1. Under **Requirements**, set **Wand of Disintegration** to exactly **+4**
   and increase its count to **3**. Only the main wand needs to be +4.
2. Add a separate **Any wand** requirement. Choose **At least** and **+1**.
3. Turn on **Allow matching extra copies** and save. Look for **Copies OK**
   on the Any wand row. Leave **Blanket Requirements** empty.

| Android editor | Saved query |
| --- | --- |
| ![Android checkbox with +1 minimum](android-editor.png) | ![Android stack and Copies OK badge](android-board.png) |

| Web editor | Saved query |
| --- | --- |
| ![Web switch with +1 minimum](web-editor.png) | ![Web stack and Copies OK badge](web-board.png) |

With +4, +1 and +0 Disintegration wands, the +1 copy meets the requirement.
With +4, +0 and +0, you need another obtainable wand at +1 or higher.
The main +4 wand never fills both roles. Each extra copy can satisfy one
such requirement. The search checks the loot you can obtain together.
It does not simulate the order of imbuing, Wand Preservation or reforging.
