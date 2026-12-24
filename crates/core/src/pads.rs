//! Controls for DuckStation and PCSX2: the keyboard and the first controller, side by side.
//! Both name PlayStation buttons and SDL controllers the same way, apart from the four
//! face buttons.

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
    let Some(start) = lines.iter().position(|l| l.trim() == "[Pad1]") else {
        return text.into();
    };
    let length = lines[start + 1..]
        .iter()
        .take_while(|l| !l.trim_start().starts_with('['))
        .count();
    let mut end = start + 1 + length;
    if lines[start..end].iter().any(|l| l.contains("SDL-")) {
        return text.into();
    }
    while lines[end - 1].trim().is_empty() {
        end -= 1;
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
}
