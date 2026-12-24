//! Controls for emulators that know only the keyboard until somebody opens their settings:
//! the keyboard and the first controller, side by side. DuckStation and PCSX2 name
//! PlayStation buttons and SDL controllers the same way, apart from the four face buttons.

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
