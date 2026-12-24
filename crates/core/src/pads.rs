//! Controls for emulators that know only the keyboard until somebody opens their settings:
//! the keyboard and the first controller, side by side. DuckStation and PCSX2 name
//! PlayStation buttons and SDL controllers the same way, apart from the four face buttons.

use crate::bios::set_ini_value;
use crate::error::Result;
use std::fs;
use std::path::{Path, PathBuf};

/// What DuckStation writes when it finds no settings file at all. Marquee makes that file
/// first, so without this there would be no controls.
const DUCKSTATION_KEYS: &str = "[Pad1]
Type = AnalogController
Up = Keyboard/UpArrow
Right = Keyboard/RightArrow
Down = Keyboard/DownArrow
Left = Keyboard/LeftArrow
Triangle = Keyboard/I
Circle = Keyboard/L
Cross = Keyboard/K
Square = Keyboard/J
Select = Keyboard/Backspace
Start = Keyboard/Enter
L1 = Keyboard/Q
R1 = Keyboard/E
L2 = Keyboard/1
R2 = Keyboard/3
L3 = Keyboard/2
R3 = Keyboard/4
LUp = Keyboard/W
LRight = Keyboard/D
LDown = Keyboard/S
LLeft = Keyboard/A
RUp = Keyboard/T
RRight = Keyboard/H
RDown = Keyboard/G
RLeft = Keyboard/F

[Hotkeys]
FastForward = Keyboard/Tab
TogglePause = Keyboard/Space
Screenshot = Keyboard/F10
ToggleFullscreen = Keyboard/F11
OpenPauseMenu = Keyboard/Escape
LoadSelectedSaveState = Keyboard/F1
SaveSelectedSaveState = Keyboard/F2
SelectPreviousSaveStateSlot = Keyboard/F3
SelectNextSaveStateSlot = Keyboard/F4
";

/// What PCSX2's automapper writes on a normal first run; Marquee skips that run.
const PCSX2_KEYS: &str = "[InputSources]
Keyboard = true
Mouse = true
SDL = true
SDLControllerEnhancedMode = true

[Pad]
MultitapPort1 = false
MultitapPort2 = false
PointerXScale = 8
PointerYScale = 8

[Pad1]
Type = DualShock2
InvertL = 0
InvertR = 0
Deadzone = 0
AxisScale = 1.33
LargeMotorScale = 1
SmallMotorScale = 1
ButtonDeadzone = 0
PressureModifier = 0.5
Up = Keyboard/Up
Right = Keyboard/Right
Down = Keyboard/Down
Left = Keyboard/Left
Triangle = Keyboard/I
Circle = Keyboard/L
Cross = Keyboard/K
Square = Keyboard/J
Select = Keyboard/Backspace
Start = Keyboard/Return
L1 = Keyboard/Q
L2 = Keyboard/1
R1 = Keyboard/E
R2 = Keyboard/3
L3 = Keyboard/2
R3 = Keyboard/4
LUp = Keyboard/W
LRight = Keyboard/D
LDown = Keyboard/S
LLeft = Keyboard/A
RUp = Keyboard/T
RRight = Keyboard/H
RDown = Keyboard/G
RLeft = Keyboard/F
";

const FACE: [&str; 4] = ["Cross", "Circle", "Square", "Triangle"];
const REST: [(&str, &str); 22] = [
    ("Up", "DPadUp"),
    ("Right", "DPadRight"),
    ("Down", "DPadDown"),
    ("Left", "DPadLeft"),
    ("Select", "Back"),
    ("Start", "Start"),
    ("L1", "LeftShoulder"),
    ("R1", "RightShoulder"),
    ("L2", "+LeftTrigger"),
    ("R2", "+RightTrigger"),
    ("L3", "LeftStick"),
    ("R3", "RightStick"),
    ("LUp", "-LeftY"),
    ("LRight", "+LeftX"),
    ("LDown", "+LeftY"),
    ("LLeft", "-LeftX"),
    ("RUp", "-RightY"),
    ("RRight", "+RightX"),
    ("RDown", "+RightY"),
    ("RLeft", "-RightX"),
    ("LargeMotor", "LargeMotor"),
    ("SmallMotor", "SmallMotor"),
];

pub(crate) fn duckstation(text: &str) -> String {
    with_controller(&with_sections(text, DUCKSTATION_KEYS), ["A", "B", "X", "Y"])
}

pub(crate) fn pcsx2(text: &str) -> String {
    with_controller(
        &with_sections(text, PCSX2_KEYS),
        ["FaceSouth", "FaceEast", "FaceWest", "FaceNorth"],
    )
}

/// Dolphin's own keys for controller 1, which it writes when it has no file yet.
const DOLPHIN_KEYS: &str = "[GCPad1]
Device = XInput2/0/Virtual core pointer
Buttons/A = `X`
Buttons/B = `Z`
Buttons/X = `C`
Buttons/Y = `S`
Buttons/Z = `D`
Buttons/Start = `Return`
Main Stick/Up = `Up`
Main Stick/Down = `Down`
Main Stick/Left = `Left`
Main Stick/Right = `Right`
Main Stick/Modifier = `Shift`
Main Stick/Calibration = 100.00 141.42 100.00 141.42 100.00 141.42 100.00 141.42
C-Stick/Up = `I`
C-Stick/Down = `K`
C-Stick/Left = `J`
C-Stick/Right = `L`
C-Stick/Modifier = `Ctrl`
C-Stick/Calibration = 100.00 141.42 100.00 141.42 100.00 141.42 100.00 141.42
Triggers/L = `Q`
Triggers/R = `W`
D-Pad/Up = `T`
D-Pad/Down = `G`
D-Pad/Left = `F`
D-Pad/Right = `H`
";

/// Dolphin finds a controller by its name, and this is the streamed one's.
const DOLPHIN_PAD: &str = "SDL/0/Xbox One S Controller";

/// By place: X and Y sit right of and above A, B lower left.
const DOLPHIN: [(&str, &str); 22] = [
    ("Buttons/A", "Button S"),
    ("Buttons/B", "Button W"),
    ("Buttons/X", "Button E"),
    ("Buttons/Y", "Button N"),
    ("Buttons/Z", "Shoulder R"),
    ("Buttons/Start", "Start"),
    ("Main Stick/Up", "Left Y+"),
    ("Main Stick/Down", "Left Y-"),
    ("Main Stick/Left", "Left X-"),
    ("Main Stick/Right", "Left X+"),
    ("C-Stick/Up", "Right Y+"),
    ("C-Stick/Down", "Right Y-"),
    ("C-Stick/Left", "Right X-"),
    ("C-Stick/Right", "Right X+"),
    ("Triggers/L", "Trigger L"),
    ("Triggers/R", "Trigger R"),
    ("Triggers/L-Analog", "Trigger L"),
    ("Triggers/R-Analog", "Trigger R"),
    ("D-Pad/Up", "Pad N"),
    ("D-Pad/Down", "Pad S"),
    ("D-Pad/Left", "Pad W"),
    ("D-Pad/Right", "Pad E"),
];

pub(crate) fn dolphin(text: &str) -> String {
    let text = with_sections(text, DOLPHIN_KEYS);
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let Some((start, end)) = section(&lines, "[GCPad1]") else {
        return text;
    };
    if lines[start..end].iter().any(|l| l.contains("SDL/")) {
        return text;
    }
    let mut missing = Vec::new();
    for (button, source) in DOLPHIN {
        let mut source = format!("`{DOLPHIN_PAD}:{source}`");
        if button.contains("Stick/") {
            // The keys' calibration asks for more in the corners than a round stick gives.
            source = format!("min({source} * 1.41, 1)");
        }
        let line = lines[start..end]
            .iter_mut()
            .find(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == button));
        match line {
            Some(line) if !line.trim_end().ends_with('=') => {
                *line = format!("{} | {source}", line.trim_end());
            }
            Some(line) => *line = format!("{button} = {source}"),
            None => missing.push(format!("{button} = {source}")),
        }
    }
    lines.splice(end..end, missing);
    lines.join("\n") + "\n"
}

const RMG_PROFILE: &str = "[Rosalie's Mupen GUI - Input Plugin Profile 0]";
const RMG_BUTTON: u8 = 0;
const RMG_AXIS: u8 = 1;

/// Action, name to show, kind, SDL's number, and for an axis 1 for right or down.
const RMG: [(&str, &str, u8, u8, u8); 18] = [
    ("A", "a", RMG_BUTTON, 0, 0),
    ("B", "x", RMG_BUTTON, 2, 0),
    ("Start", "start", RMG_BUTTON, 6, 0),
    ("DpadUp", "dpup", RMG_BUTTON, 11, 0),
    ("DpadDown", "dpdown", RMG_BUTTON, 12, 0),
    ("DpadLeft", "dpleft", RMG_BUTTON, 13, 0),
    ("DpadRight", "dpright", RMG_BUTTON, 14, 0),
    ("CButtonUp", "righty-", RMG_AXIS, 3, 0),
    ("CButtonDown", "righty+", RMG_AXIS, 3, 1),
    ("CButtonLeft", "rightx-", RMG_AXIS, 2, 0),
    ("CButtonRight", "rightx+", RMG_AXIS, 2, 1),
    ("LeftTrigger", "leftshoulder", RMG_BUTTON, 9, 0),
    ("RightTrigger", "rightshoulder", RMG_BUTTON, 10, 0),
    ("ZTrigger", "lefttrigger+", RMG_AXIS, 4, 1),
    ("AnalogStickUp", "lefty-", RMG_AXIS, 1, 0),
    ("AnalogStickDown", "lefty+", RMG_AXIS, 1, 1),
    ("AnalogStickLeft", "leftx-", RMG_AXIS, 0, 0),
    ("AnalogStickRight", "leftx+", RMG_AXIS, 0, 1),
];

/// A keyboard profile becomes "automatic": the first controller, and the keys as before.
/// RMG keeps a list for every action, parted by semicolons.
pub(crate) fn rmg(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let Some((start, end)) = section(&lines, RMG_PROFILE) else {
        return text.into();
    };
    if !lines[start..end]
        .iter()
        .any(|l| l.trim() == "DeviceType = 3")
    {
        return text.into();
    }
    for line in &mut lines[start..end] {
        let Some((key, value)) = line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else {
            continue;
        };
        let changed = match key {
            "DeviceType" => "2".to_string(),
            "DeviceName" => "\"Automatic\"".to_string(),
            _ => {
                let Some((action, part)) = key.rsplit_once('_') else {
                    continue;
                };
                let Some((_, name, kind, data, extra)) = RMG.iter().find(|r| r.0 == action) else {
                    continue;
                };
                let added = match part {
                    "Name" => name.to_string(),
                    "InputType" => kind.to_string(),
                    "Data" => data.to_string(),
                    "ExtraData" => extra.to_string(),
                    _ => continue,
                };
                match value.trim_matches('"') {
                    "" => format!("\"{added}\""),
                    keys => format!("\"{keys};{added}\""),
                }
            }
        };
        *line = format!("{key} = {changed}");
    }
    lines.join("\n") + "\n"
}

/// The streamed controller as SDL numbers it. The second pair of digits is made from the
/// name Wolf gives the pad.
const SDL_PAD: &str = "030015655e040000ea02000008040000";

/// melonDS's own numbers for the pad's buttons. The arrows are the hat and, in the upper
/// half of the number, the left stick.
const MELONDS: [(&str, i32); 12] = [
    ("A", 1),
    ("B", 0),
    ("X", 3),
    ("Y", 2),
    ("L", 4),
    ("R", 5),
    ("Select", 6),
    ("Start", 7),
    ("Up", 0x0111_0101),
    ("Right", 0x0001_0102),
    ("Down", 0x0101_0104),
    ("Left", 0x0011_0108),
];

/// It keeps keys and controller apart, and writes -1 for everything nobody has chosen.
/// Its start script writes the first file, controller included.
pub(crate) fn melonds(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let Some((start, end)) = section(&lines, "[Instance0.Joystick]") else {
        return text.into();
    };
    let ours = |line: &str| {
        let (key, value) = line.split_once('=')?;
        let (_, number) = MELONDS.iter().find(|(button, _)| *button == key.trim())?;
        Some((key.trim().to_string(), value.trim() == "-1", *number))
    };
    if lines[start..end]
        .iter()
        .filter_map(|l| ours(l))
        .any(|(_, free, _)| !free)
    {
        return text.into();
    }
    for line in &mut lines[start..end] {
        if let Some((key, _, number)) = ours(line) {
            *line = format!("{key} = {number}");
        }
    }
    lines.join("\n") + "\n"
}

/// Cemu's number for each part of the GamePad and of an SDL controller, by place: the
/// lower button is B.
const CEMU: [(u8, u8); 24] = [
    (1, 1),
    (2, 0),
    (3, 3),
    (4, 2),
    (5, 9),
    (6, 10),
    (7, 42),
    (8, 43),
    (9, 6),
    (10, 4),
    (11, 11),
    (12, 12),
    (13, 13),
    (14, 14),
    (15, 7),
    (16, 8),
    (17, 45),
    (18, 39),
    (19, 44),
    (20, 38),
    (21, 47),
    (22, 41),
    (23, 46),
    (24, 40),
];

/// A GamePad can have several controllers; one that is there already is the owner's.
pub(crate) fn cemu(text: &str) -> String {
    let end = "</emulated_controller>";
    if !text.contains("<api>Keyboard</api>") || text.matches("<api>").count() != 1 {
        return text.into();
    }
    let mappings: String = CEMU
        .iter()
        .map(|(part, button)| {
            format!("<entry><mapping>{part}</mapping><button>{button}</button></entry>\n")
        })
        .collect();
    let controller = format!(
        "\t<controller>\n<api>SDLController</api>\n<uuid>0_{SDL_PAD}</uuid>\n\
         <display_name>TV or phone</display_name>\n<mappings>\n{mappings}</mappings>\n\t</controller>\n"
    );
    text.replace(end, &(controller + end))
}

/// Eden's words for the pad. It leaves out what SDL made from the name.
fn eden(text: &str) -> String {
    let from = format!("engine:sdl,guid:03000000{},port:0", &SDL_PAD[8..]);
    let button = |n: u8| format!("button:{n}");
    let trigger = |n: u8| format!("axis:{n},threshold:0.500000,invert:+");
    let arrow = |way: &str| format!("hat:0,direction:{way}");
    let stick = |x: u8| {
        let y = x + 1;
        format!(
            "axis_x:{x},axis_y:{y},offset_x:0,offset_y:0,invert_x:+,invert_y:+,deadzone:0.150000"
        )
    };
    [
        ("button_a", button(1)),
        ("button_b", button(0)),
        ("button_x", button(3)),
        ("button_y", button(2)),
        ("button_lstick", button(9)),
        ("button_rstick", button(10)),
        ("button_l", button(4)),
        ("button_r", button(5)),
        ("button_zl", trigger(2)),
        ("button_zr", trigger(5)),
        ("button_plus", button(7)),
        ("button_minus", button(6)),
        ("button_home", button(8)),
        ("button_dup", arrow("up")),
        ("button_ddown", arrow("down")),
        ("button_dleft", arrow("left")),
        ("button_dright", arrow("right")),
        ("lstick", stick(0)),
        ("rstick", stick(3)),
    ]
    .into_iter()
    .fold(text.to_string(), |text, (name, source)| {
        let key = format!("player_0_{name}");
        let text = set_ini_value(&text, "Controls", &format!("{key}\\default"), "false");
        set_ini_value(&text, "Controls", &key, &format!("\"{from},{source}\""))
    })
}

fn xemu(text: &str) -> String {
    set_ini_value(text, "input.bindings", "port1", &format!("'{SDL_PAD}'"))
}

/// Puts the streamed controller into the text of a settings file.
type Rewrite = fn(&str) -> String;

/// Eden and xemu give a player the keyboard or one controller, never both.
fn one_or_other(id: &str, home: &Path) -> Option<(PathBuf, Rewrite)> {
    match id {
        "eden" => Some((home.join("eden/qt-config.ini"), eden)),
        "xemu" => Some((
            home.with_file_name("xdg-data").join("xemu/xemu/xemu.toml"),
            xemu,
        )),
        _ => None,
    }
}

fn set_aside(settings: &Path) -> PathBuf {
    settings.with_extension("before-stream")
}

/// For a streamed game such an emulator gets the controller; its settings are set aside.
pub(crate) fn for_stream(id: &str, home: &Path) -> Result<()> {
    let Some((settings, with)) = one_or_other(id, home) else {
        return Ok(());
    };
    let own = fs::read_to_string(&settings).unwrap_or_default();
    if let Some(folder) = settings.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(set_aside(&settings), &own)?;
    Ok(fs::write(&settings, with(&own))?)
}

/// Every start begins with the owner's own settings.
pub(crate) fn after_stream(id: &str, home: &Path) {
    if let Some((settings, _)) = one_or_other(id, home) {
        // Nothing to bring back is the usual case.
        let _ = fs::rename(set_aside(&settings), &settings);
    }
}

/// The lines after a header, up to the last one that says something.
fn section<T: AsRef<str>>(lines: &[T], header: &str) -> Option<(usize, usize)> {
    let start = lines.iter().position(|l| l.as_ref().trim() == header)? + 1;
    let mut end = start
        + lines[start..]
            .iter()
            .take_while(|l| !l.as_ref().trim_start().starts_with('['))
            .count();
    while end > start && lines[end - 1].as_ref().trim().is_empty() {
        end -= 1;
    }
    Some((start, end))
}

/// Adds the sections the file does not have; one that is there stays as it is.
fn with_sections(text: &str, defaults: &str) -> String {
    let mut out = text.trim_end().to_string();
    for section in defaults.split_inclusive("\n\n") {
        let header = section.lines().next().unwrap_or_default();
        if !text.lines().any(|l| l.trim() == header) {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            out.push_str(section.trim_end());
        }
    }
    out.push('\n');
    out
}

/// Lets the first controller play as well, beside the keys. A `[Pad1]` that already has a
/// controller is the owner's and stays as it is. `face`: bottom, right, left, top.
fn with_controller(text: &str, face: [&str; 4]) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    let Some((start, end)) = section(&lines, "[Pad1]") else {
        return text.into();
    };
    if lines[start..end].iter().any(|l| l.contains("SDL-")) {
        return text.into();
    }
    let added: Vec<String> = FACE
        .into_iter()
        .zip(face)
        .chain(REST)
        .map(|(button, source)| format!("{button} = SDL-0/{source}"))
        .collect();
    lines.splice(end..end, added.iter().map(String::as_str));
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_controller_joins_the_keyboard_once() {
        let keys = "[Hotkeys]\n\n[Pad1]\nType = AnalogController\nCross = Keyboard/K\n\n[Pad2]\n";
        let both = duckstation(keys);
        assert!(
            both.contains("[Pad1]\nType = AnalogController\nCross = Keyboard/K\nCross = SDL-0/A\n")
        );
        assert!(both.ends_with("SmallMotor = SDL-0/SmallMotor\n\n[Pad2]\n"));
        assert_eq!(duckstation(&both), both);

        let own = "[Pad1]\nCross = SDL-1/B\n\n[Hotkeys]\n";
        assert_eq!(duckstation(own), own);
    }

    #[test]
    fn a_new_file_gets_keys_and_controller() {
        let new = duckstation("[Main]\nSetupWizardIncomplete = false\n");
        assert!(new.starts_with("[Main]\nSetupWizardIncomplete = false\n\n[Pad1]\n"));
        for line in ["Start = Keyboard/Enter", "Start = SDL-0/Start", "[Hotkeys]"] {
            assert_eq!(new.matches(line).count(), 1, "{line}");
        }
        assert!(pcsx2("[UI]\n").contains("Triangle = SDL-0/FaceNorth\n"));
    }

    #[test]
    fn melonds_and_cemu_take_the_pad_beside_the_keys_unless_one_was_chosen() {
        let free =
            "[Instance0.Joystick]\nHK_Mic = -1\nA = -1\nUp = -1\n[Instance0.Keyboard]\nA = 88\n";
        let set = melonds(free);
        assert!(set.starts_with("[Instance0.Joystick]\nHK_Mic = -1\nA = 1\nUp = 17891585\n"));
        assert!(set.ends_with("[Instance0.Keyboard]\nA = 88\n"));
        assert_eq!(melonds(&set), set);
        let own = free.replace("Up = -1", "Up = 5");
        assert_eq!(melonds(&own), own);

        let def = crate::emulators::find("cemu").unwrap();
        let keys = &def
            .seed
            .iter()
            .find(|s| s.path.ends_with(".xml") && s.path.contains("controller0"))
            .unwrap()
            .contents;
        let both = cemu(keys);
        assert!(both.contains("<api>Keyboard</api>") && both.contains("<uuid>0_0300"));
        assert!(both.trim_end().ends_with("</emulated_controller>"));
        assert_eq!(cemu(&both), both);
    }

    #[test]
    fn a_stream_borrows_the_settings_of_an_emulator_with_one_input() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("xdg-config");
        let file = temp.path().join("xdg-data/xemu/xemu/xemu.toml");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let own = "[input.bindings]\nport1 = 'keyboard'\n";
        fs::write(&file, own).unwrap();
        for_stream("xemu", &home).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains("port1 = '0300"));
        after_stream("xemu", &home);
        assert_eq!(fs::read_to_string(&file).unwrap(), own);
        after_stream("xemu", &home);
        assert_eq!(fs::read_to_string(&file).unwrap(), own);

        let text = eden("[Controls]\nplayer_0_button_a\\default=true\nplayer_0_button_a=1\n");
        let line = "player_0_button_a = \"engine:sdl,guid:030000005e040000ea02000008040000,port:0,button:1\"";
        assert_eq!(text.matches("player_0_button_a = ").count(), 1);
        assert!(text.contains(line), "{text}");
        assert!(text.contains("player_0_button_a\\default = false\n"));
    }

    #[test]
    fn dolphin_keeps_its_keys_and_takes_the_streamed_controller() {
        let new = dolphin("");
        for line in [
            "Buttons/A = `X` | `SDL/0/Xbox One S Controller:Button S`\n",
            "Main Stick/Up = `Up` | min(`SDL/0/Xbox One S Controller:Left Y+` * 1.41, 1)\n",
            "Triggers/L-Analog = `SDL/0/Xbox One S Controller:Trigger L`\n",
        ] {
            assert_eq!(new.matches(line).count(), 1, "{line}");
        }
        assert_eq!(dolphin(&new), new);

        let changed = dolphin("[GCPad1]\nButtons/A = `M`\nButtons/B = \n[GCPad2]\nDevice = none\n");
        assert!(changed.contains("Buttons/A = `M` | `SDL/0/"));
        assert!(changed.contains("Buttons/B = `SDL/0/"));
        assert!(changed.ends_with("[GCPad2]\nDevice = none\n"));
        let own = "[GCPad1]\nDevice = SDL/0/Pad\nButtons/A = `Button S`\n";
        assert_eq!(dolphin(own), own);
    }
}
