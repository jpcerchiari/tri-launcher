//! Tradução dos nomes de tecla (1.13 em diante) para os códigos do LWJGL 2.

pub const UNBOUND: &str = "key.keyboard.unknown";

/// Código usado até a 1.12, ou `None` se a tecla não existia.
pub fn legacy_code(name: &str) -> Option<i32> {
    if name == UNBOUND {
        return Some(0);
    }
    if let Some(button) = name.strip_prefix("key.mouse.") {
        return match button {
            "left" => Some(-100),
            "right" => Some(-99),
            "middle" => Some(-98),
            // Os nomes contam a partir de 1; os códigos, a partir de 0.
            number => number
                .parse::<i32>()
                .ok()
                .filter(|n| (4..=16).contains(n))
                .map(|n| n - 101),
        };
    }
    let key = name.strip_prefix("key.keyboard.")?;
    CODES
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, code)| *code)
}

const CODES: &[(&str, i32)] = &[
    ("escape", 1),
    ("1", 2),
    ("2", 3),
    ("3", 4),
    ("4", 5),
    ("5", 6),
    ("6", 7),
    ("7", 8),
    ("8", 9),
    ("9", 10),
    ("0", 11),
    ("minus", 12),
    ("equal", 13),
    ("backspace", 14),
    ("tab", 15),
    ("q", 16),
    ("w", 17),
    ("e", 18),
    ("r", 19),
    ("t", 20),
    ("y", 21),
    ("u", 22),
    ("i", 23),
    ("o", 24),
    ("p", 25),
    ("left.bracket", 26),
    ("right.bracket", 27),
    ("enter", 28),
    ("left.control", 29),
    ("a", 30),
    ("s", 31),
    ("d", 32),
    ("f", 33),
    ("g", 34),
    ("h", 35),
    ("j", 36),
    ("k", 37),
    ("l", 38),
    ("semicolon", 39),
    ("apostrophe", 40),
    ("grave.accent", 41),
    ("left.shift", 42),
    ("backslash", 43),
    ("z", 44),
    ("x", 45),
    ("c", 46),
    ("v", 47),
    ("b", 48),
    ("n", 49),
    ("m", 50),
    ("comma", 51),
    ("period", 52),
    ("slash", 53),
    ("right.shift", 54),
    ("keypad.multiply", 55),
    ("left.alt", 56),
    ("space", 57),
    ("caps.lock", 58),
    ("f1", 59),
    ("f2", 60),
    ("f3", 61),
    ("f4", 62),
    ("f5", 63),
    ("f6", 64),
    ("f7", 65),
    ("f8", 66),
    ("f9", 67),
    ("f10", 68),
    ("num.lock", 69),
    ("scroll.lock", 70),
    ("keypad.7", 71),
    ("keypad.8", 72),
    ("keypad.9", 73),
    ("keypad.subtract", 74),
    ("keypad.4", 75),
    ("keypad.5", 76),
    ("keypad.6", 77),
    ("keypad.add", 78),
    ("keypad.1", 79),
    ("keypad.2", 80),
    ("keypad.3", 81),
    ("keypad.0", 82),
    ("keypad.decimal", 83),
    ("f11", 87),
    ("f12", 88),
    ("f13", 100),
    ("f14", 101),
    ("f15", 102),
    ("keypad.equal", 141),
    ("keypad.enter", 156),
    ("right.control", 157),
    ("keypad.divide", 181),
    ("print.screen", 183),
    ("right.alt", 184),
    ("pause", 197),
    ("home", 199),
    ("up", 200),
    ("page.up", 201),
    ("left", 203),
    ("right", 205),
    ("end", 207),
    ("down", 208),
    ("page.down", 209),
    ("insert", 210),
    ("delete", 211),
    ("left.win", 219),
    ("right.win", 220),
    ("menu", 221),
];

#[cfg(test)]
mod tests {
    use super::legacy_code;

    #[test]
    fn matches_the_defaults_of_old_versions() {
        assert_eq!(legacy_code("key.keyboard.left.shift"), Some(42));
        assert_eq!(legacy_code("key.keyboard.w"), Some(17));
        assert_eq!(legacy_code("key.keyboard.f5"), Some(63));
        assert_eq!(legacy_code("key.keyboard.unknown"), Some(0));
        assert_eq!(legacy_code("key.mouse.left"), Some(-100));
        assert_eq!(legacy_code("key.mouse.middle"), Some(-98));
        assert_eq!(legacy_code("key.mouse.4"), Some(-97));
        assert_eq!(legacy_code("key.keyboard.f25"), None);
    }
}
