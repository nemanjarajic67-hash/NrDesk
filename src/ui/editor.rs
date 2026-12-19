use super::*;
const BACK: Area = (32, 28, 138, 48);
const ROWS: [(usize, &str, &str); 5] = [
    (
        10,
        "GPU rendering",
        "Use Direct2D during playback. CPU rendering is the default.",
    ),
    (
        15,
        "Hardware video decoding",
        "Use D3D11 when preparing new videos. Existing caches stay unchanged.",
    ),
    (
        13,
        "Pause when idle",
        "Stop playback after 5 minutes without input. Resume on activity.",
    ),
    (
        14,
        "Pause for 15 minutes",
        "Resume automatically, or switch off to end the break early.",
    ),
    (
        16,
        "Clear unused cache",
        "Keep your videos and current wallpaper. Other videos may need preparation.",
    ),
];
fn row(i: usize) -> Area {
    (32, 117 + i as i32 * 104, 832, 92)
}
pub(super) fn buttons() -> Vec<(usize, Area)> {
    let mut v = vec![(12, BACK)];
    v.extend(ROWS.iter().enumerate().map(|(i, r)| (r.0, row(i))));
    v
}
pub(super) unsafe fn draw(d: HDC, s: &Status) {
    let focus = FOCUS.get();
    block(d, (0, 0, WIDTH, HEIGHT), 0, BG);
    block(d, BACK, 48, if focus == 12 { 0x36363a } else { PANEL });
    label(d, BACK, "‹  Library", 17, 0x5caaff, true, true);
    label(
        d,
        (190, 21, 516, 60),
        "Playback Options",
        32,
        TEXT,
        true,
        true,
    );
    let enabled = [s.hardware, s.decode, s.idle, s.timed, false];
    for (i, (id, name, desc)) in ROWS.iter().enumerate() {
        let a = row(i);
        let y = a.1;
        block(d, a, 28, if focus == *id { 0x29292e } else { PANEL });
        label(d, (56, y + 12, 660, 32), name, 19, TEXT, true, false);
        label(d, (56, y + 45, 678, 32), desc, 15, FAINT, false, false);
        if *id == 16 {
            let busy = s.preparing || s.importing;
            label(
                d,
                (736, y + 21, 110, 50),
                if busy { "Busy" } else { "Clear" },
                17,
                if busy { FAINT } else { 0x5caaff },
                true,
                true,
            );
        } else {
            block(
                d,
                (783, y + 31, 52, 30),
                30,
                if enabled[i] { GREEN } else { 0x48484a },
            );
            block(
                d,
                (if enabled[i] { 808 } else { 786 }, y + 34, 24, 24),
                24,
                TEXT,
            );
        }
    }
    label(
        d,
        (32, 636, 832, 38),
        "GPU performance varies by device. Unsupported modes fall back to CPU.",
        15,
        FAINT,
        false,
        true,
    );
}
