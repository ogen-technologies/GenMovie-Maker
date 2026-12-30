# GenMovie Maker 1.2.0 · Editing guide

[Install and make your first video](../README.en.md) · [Guide en français](GUIDE.md)

Launch `genmovie-maker --language en --multitrack` after installing the Ubuntu
package, or `./run.sh --language en --multitrack` from the built workspace.
The **Superposition** demo includes two generated landscapes, a title and
stereo timing pulses. It works offline with no source files.

## Get around the window

The three-line button next to the logo opens **Project**. Drag the project
name to move the window, double-click it to maximize or restore, and press
**F2** to rename the project. On narrow screens the active workspace name
opens a selector. The side panels return when you widen the window.

Click the timecode or press **Ctrl+G** to go to a frame, counting from zero.
You can also enter a timecode. At 30000/1001 or 60000/1001 fps, toggle
**NDF/DF** to choose non-drop-frame or drop-frame numbering. In DF mode at
30000/1001 fps, frame 1800 is `00:01:00;02`. Both modes keep every frame.
Press **Alt+T** to pick a layer at the playhead. Use the arrow keys and
Enter to select a title or a shape, or open a nested composition.

Press **K** to pause at that frame. **F11** hides the editing handles and
panels, keeping the playback controls in the title bar. Press **F11** again
to resume editing.

Press **Ctrl+F**, type `cre` to find “Crêtes du soir”, then press **Down**.
**Shift+F10** opens the media actions without moving the playhead.
**Enter** jumps to the matching clip. **Escape** clears the search field.
Use **F6** and **Shift+F6** to cycle between panels.

## Edit the demo

1. At frame 50, toggle the eye on V2. The second landscape has 45% opacity.
   The A2 track starts 240 stereo frames later than the picture, a 5 ms delay.
   Hold **Alt** and drag the audio to change that delay.
2. Select V2 and go to frame 80. Press **S** to split the clip and linked audio.
   **Ctrl+Z** undoes the entire edit. The target track determines where the
   cut happens. **Ctrl+Up** and **Ctrl+Down** switch tracks. **Ctrl+L** lists
   clips on the target track. **F6** moves between panels.
3. Select **HORIZON** and drag it in the monitor. **Shift** constrains
   movement to one axis. Click a diamond to start animating a property.
   **G** toggles the graph and **U** filters animated properties. Use
   **Ctrl+click** to select keys and **Shift+click** to select a range.
   **Ctrl+wheel** zooms the timeline. **Alt+wheel** scales the vertical axis.
4. Choose **Effects** for an elliptical or rectangular mask. Adjust the
   feathering, move the mask and animate its center. Press **Ctrl+Shift+H**
   for the histogram, waveform, RGB parade and vectorscope.
5. Right-click a clip to change speed. A speed keyframe sets the rate until
   the next keyframe. At 0% the picture freezes and audio goes silent.
   Reverse playback uses negative values. Speed changes pitch and leaves
   the clip duration unchanged. Remove the crossfade first.
6. Under **Project → Import and create**, add an ellipse and a title. In the title inspector
   choose the ellipse as the alpha matte. The ellipse controls coverage and is
   hidden in the output. To move several layers together, add a null object,
   select it as their parent and animate its X and Y coordinates. Set its
   clockwise rotation, horizontal and vertical scale and anchor in the
   inspector. Dragging a child to the right moves it to the right on screen
   even when its parent is rotated.

## Nest a timeline

To try the finished example, copy [Sequence.json](Sequence.json) into a new
folder as `project.json`. Open the folder in the editor. Its two instances
are already independent and all media are generated locally. This example
uses an older format and opens read-only. Choose **Save a copy…** and select
another empty folder to edit it. The Ubuntu package includes both sample
projects under `/usr/share/doc/genmovie-maker/docs/`.

Open **Superposition**, go to frame 80 and use **Ctrl+P** to find
**Compositions**. Choose **New composition → Nest timeline**. Click
**Split at playhead** and set the second **Instance gain** to 75%.
Open that instance and try a cut on V2. The breadcrumb takes you back to
the main edit. Edits to the definition apply to all its instances.
Use **Make independent** before editing one copy separately.

Instances have their own start, trim and gain. All definitions use the same
source dimensions and frame rate. Graphics are composited above the video
tracks. Import new media from the main edit.

## Bring in your footage

Press **Ctrl+N** for an empty project, then **Ctrl+I** to import into the media
bin. Drop files on a track to insert at the pointer or on the program monitor
to append. A failed import stays in the queue while the next file is checked.
Retry, locate the file or dismiss the error. Filter and sort before selecting
multiple clips. Appending a selection is a single undoable edit.

Matching the first clip’s dimensions preserves the frame rate and sample rate.
For slower files, right-click a source in the media bin to build its playback
proxy or inspect its presentation index. Stopped frames and exports use the
original. Drag the playhead for proxy previews and release to request an
exact frame. Alpha footage uses the original to retain transparency.
To reconnect a moved file use **Relink**.

In the source monitor, press **I** and **O** to set the first and last included
frames. Choose a free position, insert with ripple, or overwrite. Press **Space**
to play and return to the start, **J/K/L** to reverse, pause and play, and
the arrow keys to step. Forward playback monitors source audio when available.
**Compare** shows source and program side by side in larger windows.
**Ctrl+P** opens the command search.

## Animate a subject or style a shot

To try all 30 examples, copy the [sample project](Bibliotheque.json)
into a new folder as `project.json` and open that folder with **Ctrl+O**.
The Ubuntu package also includes the JSON examples in
`/usr/share/doc/genmovie-maker/docs/`. Each example
lasts two seconds. The captions are part of the French sample project.

Select a clip, a title or a shape and press **Ctrl+M** to open **Presets**.
Search within the current group with English or French keywords. Try
**zoom in** or **Ken Burns** in Motion, **B&W** in Color, and **lens flare**
in Film. Use the arrow keys to navigate the results. In **Motion**,
choose a duration in frames. The movement starts at the beginning of the
visible range, except for the exit preset, which ends at the last frame.
Applying a movement writes editable keyframes. Review the affected properties
before allowing existing keys to be replaced. One **Ctrl+Z** restores them.

For a clip, try **Color** or **Film**. Compare the sample scene with
**Original**, set the amount and choose **Add effect** to see it on your
own footage. Motion presets, grain, dust, light leaks and the anamorphic
flare have a sample timeline. Color previews are still images. The
[French guide](EFFETS.md) covers all 35 presets.

Open the clip inspector and select **Effects** to edit the stack. Add up to
eight corrections, drag the value or enter it directly, bypass one correction
or change the order. The stack follows the clip through cuts and nested edits.

## Reframe for another screen

Open the **Portrait** demo or run `genmovie-maker --language en --portrait`.
Press **Ctrl+Shift+R** to open **Output versions**. Use **Page Up** and
**Page Down** to visit the framing keyframes at 25 and 75. Drag the crop
or resize it from its lower right corner. **Esc** cancels a drag and
**Ctrl+Z** undoes a change. The crop includes titles, so check the edges.

Choose **Original** to position titles and clips directly in the monitor.
Switch to the square version to see the same edit with independent framing.
**Ctrl+E** exports the active version. A queued export keeps its original
framing even if you switch to another version while it runs.

## Copy a look to another clip

In **Effects**, click **Copy**, select another clip and click **Paste**.
Confirm before replacing an existing stack. The new effects retain the
original order, values and enabled states. You can edit each copy separately.
Base adjustments stay in place. **Ctrl+Z** undoes the entire paste.

## Save and export

When switching or closing a modified project, choose **Save** (or **Save as…**
for a new project), **Discard changes** or **Cancel**. The project stays open
if you cancel the folder picker or the save fails.

Use **Ctrl+S** and select an empty directory. Keep the whole project directory
together. Ordinary saves reference the original footage. The portable copy
command collects the referenced media. Projects from 0.1 through 0.9 open
read-only and can be saved as new schema 7 copies in a separate directory.
After a crash, reopen the folder to recover the latest valid revision.

Projects from 0.10, 0.11, 0.12 and 1.2 share schema 7. Opening a project checks its
source paths and available fingerprints in the background. **Cancel** keeps
the previous project open. For missing or changed files, select an item and
click **Locate…** to open the project and choose the matching file. Save
the project to keep the repaired link. **Skip for this session** keeps the
links intact. **Open read-only** also releases the writer lock.
After reopening a bin with no clips, inserting the first clip still offers
to match its display dimensions while preserving the project frame rate and sound.

## Review and export a work range

Press **X** to mark the clip at the playhead on the active track. Use
**Ctrl+Left** or **Ctrl+Right** to reach adjacent edit points, or set
**I** and **O** directly. **O** includes the current frame. Drag either
ruler handle or press **Ctrl+Shift+G** to enter frame numbers or timecodes.
Open **Project → Demos → Mouvement** and try frames **75** through **124**
at 25 fps. This gives two seconds across the edit at frame 100.
**Shift+X** fits the range.
**Shift+I** and **Shift+O** jump to its first and last frames.

![Work range on a small screen](range-en.png)

Press **Shift+Space** to play once or **Ctrl+Shift+Space** to loop.
**K** pauses in place. **Space** during playback returns to the original
position. **Alt+X** clears the range. Range marks belong to the window
and do not change the document or its undo history.

**Ctrl+E** checks the destination, media, glyphs and encoders
before you confirm an export. Check the estimated size and free space.
A warning indicates a potential shortage. The render is blocked when the
minimum required space is unavailable. The queue keeps a frozen revision. Use MP4 for
sharing or Matroska with FFV1 and PCM for lossless checks. The render queue
encodes one job at a time in this window. Interrupted jobs wait for an explicit
restart. The most recent eight completed exports include timing, throughput,
audio format and sampled memory statistics. The CLI exposes the same data
with `export --json`. SubRip export includes caption layers only.

Run `genmovie-render --language en --help` for the English command guide.
JSON output is independent of the language. Some details in engine and
library diagnostics remain in French. This development release has been tested
offscreen on the CPU. Physical display, GPU and audio tests remain open.
See [installation](../README.en.md), [build instructions](../CONTRIBUTING.md#building-from-source), [results](VALIDATION.md) and
[third-party notices](DEPENDANCES.md).
