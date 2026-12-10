// Builds src-tauri/assets/menu-logo@2x.png: our logo as the sprite sheet Hytale's main menu plays
// while the game runs from Hytale: Infinite (see MENU_LOGO in src-tauri/src/game_window.rs, and
// infinite_core::menu_logo). Needs ffmpeg and ffprobe on PATH, built with libvpx.
//
//   node scripts/menu-logo-sheet.mjs
//
// The source is the orbit: the emblem, with the airship flying round it. Hytale's menus can play
// sprite sheets but can't move anything, so this is how the airship flies there. Every other frame
// is kept (24 fps → 12), cropped to where the airship goes, scaled to 528×346, 9 to a row. If any
// of these numbers change, change MENU_LOGO to match (its test compares it with the sheet).
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const FRAME_WIDTH = 528;
const FRAME_HEIGHT = 346;
const PER_ROW = 9;
const STEP = 2;
// The part of the 944×686 source the airship flies through (with a few pixels to spare), and the
// emblem's left edge in it: the menu lines that edge up with Hytale's buttons.
const CROP = { x: 121, y: 125, width: 712, height: 467 };
const EMBLEM_LEFT = 184;

const input = fileURLToPath(new URL("../src/assets/logo/orbit.webm", import.meta.url));
const output = fileURLToPath(new URL("../src-tauri/assets/menu-logo@2x.png", import.meta.url));

// libvpx decodes the video's transparency; ffmpeg's own VP9 decoder drops it.
const vp9 = ["-c:v", "libvpx-vp9"];
const sourceFrames = Number(
  execFileSync("ffprobe", [
    "-v", "error", ...vp9, "-count_frames", "-select_streams", "v:0",
    "-show_entries", "stream=nb_read_frames", "-of", "csv=p=0", input,
  ]).toString().trim(),
);
const frames = Math.ceil(sourceFrames / STEP);
const rows = Math.ceil(frames / PER_ROW);

execFileSync("ffmpeg", [
  "-v", "error", "-y", ...vp9, "-i", input,
  "-vf", [
    `select='not(mod(n\\,${STEP}))'`,
    `crop=${CROP.width}:${CROP.height}:${CROP.x}:${CROP.y}`,
    // Scaled premultiplied, so the edges don't pick up the black of the transparent pixels.
    "format=gbrap,premultiply=inplace=1",
    `scale=${FRAME_WIDTH}:${FRAME_HEIGHT}:flags=lanczos`,
    "unpremultiply=inplace=1,format=rgba",
    // Fill the last row with transparent frames, so the sheet is one image.
    `tpad=stop=${rows * PER_ROW - frames}:stop_mode=add:color=0x00000000`,
    `tile=${PER_ROW}x${rows}`,
  ].join(","),
  "-frames:v", "1", "-compression_level", "9", "-pred", "mixed", output,
], { stdio: "inherit" });

const insetLeft = Math.round(((EMBLEM_LEFT - CROP.x) * FRAME_WIDTH) / CROP.width);
console.log(`${output}
  ${PER_ROW * FRAME_WIDTH}x${rows * FRAME_HEIGHT} pixels: ${frames} frames of ${FRAME_WIDTH}x${FRAME_HEIGHT}, ${PER_ROW} to a row
  MENU_LOGO: frame_width: ${FRAME_WIDTH}, frame_height: ${FRAME_HEIGHT}, per_row: ${PER_ROW}, frames: ${frames}, inset_left: ${insetLeft}`);
