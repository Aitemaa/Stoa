use std::collections::HashMap;

use stoa_ui::Key;

const FIRST_CODE: u32 = 8;
const NUMBERS: [(u32, &str); 16] = [
    (0x20, "space"),
    (0x3f, "question"),
    (0xfe20, "ISO_Left_Tab"),
    (0xff09, "Tab"),
    (0xff0d, "Return"),
    (0xff1b, "Escape"),
    (0xff50, "Home"),
    (0xff51, "Left"),
    (0xff52, "Up"),
    (0xff53, "Right"),
    (0xff54, "Down"),
    (0xff55, "Prior"),
    (0xff56, "Next"),
    (0xff57, "End"),
    (0xff8d, "KP_Enter"),
    (0xffbe, "F1"),
];

#[derive(Debug, Default, PartialEq)]
pub struct Keymap {
    groups: HashMap<u32, Vec<[String; 2]>>,
}

impl Keymap {
    pub fn parse(text: &str) -> Self {
        let codes: HashMap<&str, u32> = text
            .lines()
            .filter_map(|line| {
                let (name, code) = line.trim().strip_prefix('<')?.split_once('>')?;
                let code = code.trim().strip_prefix('=')?.trim_end_matches(';');
                Some((name, code.trim().parse().ok()?))
            })
            .collect();
        let groups = text.split("key <").skip(1).filter_map(|entry| {
            let (name, rest) = entry.split_once('>')?;
            let body = rest.split_once("};").map_or(rest, |(body, _)| body);
            let code = codes.get(name)?.checked_sub(FIRST_CODE)?;
            Some((code, symbol_lists(body)))
        });
        Self {
            groups: groups.collect(),
        }
    }

    pub fn key(&self, code: u32, group: u32, shift: bool, control: bool) -> Option<Key> {
        let groups = self.groups.get(&code);
        let symbols = groups.and_then(|g| g.get(group as usize).or(g.first()));
        let [plain, shifted] = symbols?;
        if shift && shifted == "question" {
            return Some(Key::Help);
        }
        let letter = match plain.as_str() {
            name if name.len() == 1 => name.to_ascii_lowercase(),
            _ if code == 19 => "r".into(),
            _ if code == 22 => "u".into(),
            _ => String::new(),
        };
        Some(match (plain.as_str(), letter.as_str()) {
            ("Escape", _) => Key::Escape,
            ("Tab", _) if shift => Key::BackTab,
            ("ISO_Left_Tab", _) => Key::BackTab,
            ("Tab", _) => Key::Tab,
            ("Return" | "KP_Enter", _) => Key::Enter,
            ("space", _) => Key::Space,
            ("Up", _) => Key::Up,
            ("Down", _) => Key::Down,
            ("Left", _) => Key::Left,
            ("Right", _) => Key::Right,
            ("Home", _) => Key::Home,
            ("End", _) => Key::End,
            ("Prior" | "Page_Up", _) => Key::PageUp,
            ("Next" | "Page_Down", _) => Key::PageDown,
            ("F1" | "question", _) => Key::Help,
            (_, "r") if control => Key::Check,
            (upper, "u") if shift || upper == "U" => Key::UpdateAll,
            (_, "u") if !control => Key::Update,
            _ => return None,
        })
    }
}

fn symbol_lists(body: &str) -> Vec<[String; 2]> {
    let mut lists = Vec::new();
    let mut is_action = false;
    let mut before = "";
    for (at, part) in body.split('[').enumerate() {
        if at == 0 {
            before = part;
            continue;
        }
        let (inside, after) = part.split_once(']').unwrap_or((part, ""));
        if before.ends_with(|c: char| c.is_ascii_alphanumeric()) {
            is_action = before.ends_with("actions");
        } else if !is_action {
            let mut names = inside.split(',').map(|name| symbol_name(name.trim()));
            let mut next = || names.next().unwrap_or_default();
            lists.push([next(), next()]);
        }
        before = after.trim_end();
    }
    lists
}

fn symbol_name(symbol: &str) -> String {
    let number = symbol
        .strip_prefix("0x")
        .and_then(|hex| u32::from_str_radix(hex, 16).ok());
    let Some(number) = number else {
        return symbol.to_string();
    };
    match NUMBERS.iter().find(|(n, _)| *n == number) {
        Some((_, name)) => name.to_string(),
        None => char::from_u32(number)
            .filter(char::is_ascii_alphanumeric)
            .map_or(symbol.to_string(), String::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GERMAN_AND_RUSSIAN: &str = r#"
xkb_keymap {
xkb_keycodes "(unnamed)" {
	minimum = 8;
	<ESC>                = 9;
	<AE11>               = 20;
	<TAB>                = 23;
	<AD04>               = 27;
	<AD07>               = 30;
	<LFSH>               = 50;
};
xkb_symbols "(unnamed)" {
	name[1]="German";
	key <ESC>                {	[          Escape ] };
	key <TAB>                {	[             Tab,    ISO_Left_Tab ] };
	key <AE11>               {
		type[1]= "FOUR_LEVEL",
		symbols[1]= [          ssharp,        question,       backslash ],
		symbols[2]= [           minus,      underscore ]
	};
	key <AD04>               {	[ r, R ], [ Cyrillic_ka, Cyrillic_KA ] };
	key <AD07>               {
		type= "ALPHABETIC",
		symbols[Group1]= [               u,               U ],
		symbols[Group2]= [    Cyrillic_ghe,    Cyrillic_GHE ]
	};
	key <LFSH>               {
		symbols[1]= [         Shift_L ],
		actions[1]= [ SetMods(modifiers=Shift) ]
	};
};
};
"#;

    #[test]
    fn follows_the_layout() {
        let map = Keymap::parse(GERMAN_AND_RUSSIAN);
        assert_eq!(map.key(1, 0, false, false), Some(Key::Escape));
        assert_eq!(map.key(15, 0, true, false), Some(Key::BackTab));
        assert_eq!(map.key(12, 0, true, false), Some(Key::Help));
        assert_eq!(map.key(12, 0, false, false), None);
        assert_eq!(map.key(22, 0, false, false), Some(Key::Update));
        assert_eq!(map.key(22, 0, true, false), Some(Key::UpdateAll));
        assert_eq!(map.key(42, 0, true, false), None);
        assert_eq!(map.key(99, 0, false, false), None);
    }

    #[test]
    fn letters_work_by_position_in_other_scripts() {
        let map = Keymap::parse(GERMAN_AND_RUSSIAN);
        assert_eq!(map.key(22, 1, false, false), Some(Key::Update));
        assert_eq!(map.key(19, 1, false, true), Some(Key::Check));
        assert_eq!(map.key(19, 1, false, false), None);
        assert_eq!(map.key(1, 1, false, false), Some(Key::Escape));
    }

    #[test]
    fn symbols_can_be_numbers() {
        let text = "<K1> = 9;\n<K2> = 10;\nkey <K1> {\t[ 0x3f ] };\nkey <K2> {\t[ 0x75, 0x55 ] };";
        let map = Keymap::parse(text);
        assert_eq!(map.key(1, 0, false, false), Some(Key::Help));
        assert_eq!(map.key(2, 0, true, false), Some(Key::UpdateAll));
    }

    #[test]
    fn odd_input_is_harmless() {
        for text in ["", "key <", "key <A> { [", "<A> = 9;\nkey <A> { ]] [ };"] {
            assert_eq!(Keymap::parse(text).key(1, 0, false, false), None, "{text}");
        }
    }
}
