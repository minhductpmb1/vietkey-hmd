pub const WORD_CAPACITY: usize = 32;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    Telex,
    Vni,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Placement {
    #[default]
    Classic,
    Modern,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Shape {
    #[default]
    Plain,
    Circumflex,
    Breve,
    Horn,
    Stroke,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tone {
    #[default]
    None,
    Acute,
    Grave,
    Hook,
    Tilde,
    Dot,
}

#[derive(Clone, Copy, Default)]
struct Letter {
    base: u8,
    upper: bool,
    shape: Shape,
}

impl Letter {
    fn new(key: u8) -> Self {
        Self {
            base: key.to_ascii_lowercase(),
            upper: key.is_ascii_uppercase(),
            shape: Shape::Plain,
        }
    }

    fn glyph(self, tone: Tone) -> u16 {
        // Order: unmarked, sắc, huyền, hỏi, ngã, nặng.
        let (lower, upper) = match (self.base, self.shape) {
            (b'a', Shape::Breve) => (
                ['ă', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ'],
                ['Ă', 'Ắ', 'Ằ', 'Ẳ', 'Ẵ', 'Ặ'],
            ),
            (b'a', Shape::Circumflex) => (
                ['â', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ'],
                ['Â', 'Ấ', 'Ầ', 'Ẩ', 'Ẫ', 'Ậ'],
            ),
            (b'e', Shape::Circumflex) => (
                ['ê', 'ế', 'ề', 'ể', 'ễ', 'ệ'],
                ['Ê', 'Ế', 'Ề', 'Ể', 'Ễ', 'Ệ'],
            ),
            (b'o', Shape::Circumflex) => (
                ['ô', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ'],
                ['Ô', 'Ố', 'Ồ', 'Ổ', 'Ỗ', 'Ộ'],
            ),
            (b'o', Shape::Horn) => (
                ['ơ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ'],
                ['Ơ', 'Ớ', 'Ờ', 'Ở', 'Ỡ', 'Ợ'],
            ),
            (b'u', Shape::Horn) => (
                ['ư', 'ứ', 'ừ', 'ử', 'ữ', 'ự'],
                ['Ư', 'Ứ', 'Ừ', 'Ử', 'Ữ', 'Ự'],
            ),
            (b'a', _) => (
                ['a', 'á', 'à', 'ả', 'ã', 'ạ'],
                ['A', 'Á', 'À', 'Ả', 'Ã', 'Ạ'],
            ),
            (b'e', _) => (
                ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ'],
                ['E', 'É', 'È', 'Ẻ', 'Ẽ', 'Ẹ'],
            ),
            (b'i', _) => (
                ['i', 'í', 'ì', 'ỉ', 'ĩ', 'ị'],
                ['I', 'Í', 'Ì', 'Ỉ', 'Ĩ', 'Ị'],
            ),
            (b'o', _) => (
                ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ'],
                ['O', 'Ó', 'Ò', 'Ỏ', 'Õ', 'Ọ'],
            ),
            (b'u', _) => (
                ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ'],
                ['U', 'Ú', 'Ù', 'Ủ', 'Ũ', 'Ụ'],
            ),
            (b'y', _) => (
                ['y', 'ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ'],
                ['Y', 'Ý', 'Ỳ', 'Ỷ', 'Ỹ', 'Ỵ'],
            ),
            (b'd', Shape::Stroke) => return if self.upper { 'Đ' } else { 'đ' } as u16,
            _ => {
                return if self.upper {
                    self.base.to_ascii_uppercase()
                } else {
                    self.base
                } as u16;
            }
        };
        (if self.upper {
            upper[tone as usize]
        } else {
            lower[tone as usize]
        }) as u16
    }
}

fn vowel(base: u8) -> bool {
    matches!(base, b'a' | b'e' | b'i' | b'o' | b'u' | b'y')
}

#[derive(Clone, Copy)]
pub struct Rendered {
    glyphs: [u16; WORD_CAPACITY],
    len: usize,
}

pub struct Edit<'a> {
    pub erase: usize,
    pub insert: &'a [u16],
}

impl Rendered {
    pub fn as_slice(&self) -> &[u16] {
        &self.glyphs[..self.len]
    }

    pub fn edit_to<'a>(&self, next: &'a Self) -> Edit<'a> {
        let common = self
            .as_slice()
            .iter()
            .zip(next.as_slice())
            .take_while(|(old, new)| old == new)
            .count();
        Edit {
            erase: self.len - common,
            insert: &next.as_slice()[common..],
        }
    }

    pub fn equals_after_key(&self, next: &Self, key: u8) -> bool {
        next.as_slice().split_last() == Some((&u16::from(key), self.as_slice()))
    }

    pub fn equals_after_backspace(&self, next: &Self) -> bool {
        self.as_slice()
            .split_last()
            .is_some_and(|(_, prefix)| prefix == next.as_slice())
    }
}

#[derive(Clone, Copy, Default)]
pub struct Word {
    letters: [Letter; WORD_CAPACITY],
    len: usize,
    tone: Tone,
    last_key: u8,
    literal: bool,
    overflow: bool,
}

impl Word {
    pub fn clear(&mut self) {
        self.len = 0;
        self.tone = Tone::None;
        self.last_key = 0;
        self.literal = false;
        self.overflow = false;
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn syllable(&self) -> Option<(usize, usize)> {
        let letters = &self.letters[..self.len];
        let mut start = letters.iter().position(|letter| vowel(letter.base))?;
        if start == 1 && letters.get(2).is_some_and(|letter| vowel(letter.base)) {
            let first = letters[0].base;
            let second = letters[1].base;
            if (first, second) == (b'q', b'u') || (first, second) == (b'g', b'i') {
                start = 2;
            }
        }
        let end = letters[start..]
            .iter()
            .position(|letter| !vowel(letter.base))
            .map_or(self.len, |offset| start + offset);
        Some((start, end))
    }

    fn valid_syllable(&self, start: usize, end: usize) -> bool {
        let mut bases = [0; WORD_CAPACITY];
        for (base, letter) in bases.iter_mut().zip(&self.letters[..self.len]) {
            *base = letter.base;
        }
        let onset = &bases[..start];
        let nucleus = &bases[start..end];
        let coda = &bases[end..self.len];
        matches!(
            onset,
            b"" | b"b"
                | b"c"
                | b"ch"
                | b"d"
                | b"g"
                | b"gh"
                | b"gi"
                | b"h"
                | b"k"
                | b"kh"
                | b"l"
                | b"m"
                | b"n"
                | b"ng"
                | b"ngh"
                | b"nh"
                | b"p"
                | b"ph"
                | b"q"
                | b"qu"
                | b"r"
                | b"s"
                | b"t"
                | b"th"
                | b"tr"
                | b"v"
                | b"x"
        ) && matches!(
            nucleus,
            b"a" | b"e"
                | b"i"
                | b"o"
                | b"u"
                | b"y"
                | b"ai"
                | b"ao"
                | b"au"
                | b"ay"
                | b"eo"
                | b"eu"
                | b"ia"
                | b"ie"
                | b"iu"
                | b"oa"
                | b"oe"
                | b"oi"
                | b"oo"
                | b"ua"
                | b"ue"
                | b"ui"
                | b"uo"
                | b"uu"
                | b"uy"
                | b"ya"
                | b"ye"
                | b"ieu"
                | b"oai"
                | b"oao"
                | b"oay"
                | b"oeo"
                | b"uai"
                | b"uao"
                | b"uau"
                | b"uay"
                | b"uoi"
                | b"uou"
                | b"uya"
                | b"uye"
                | b"uyu"
                | b"yeu"
        ) && matches!(
            coda,
            b"" | b"c" | b"ch" | b"m" | b"n" | b"ng" | b"nh" | b"p" | b"t"
        )
    }

    fn tone_position(&self, placement: Placement) -> Option<usize> {
        let (start, end) = self.syllable()?;
        let vowels = &self.letters[start..end];
        let shaped = vowels
            .iter()
            .rposition(|letter| letter.shape != Shape::Plain);
        if let Some(index) = shaped {
            return Some(start + index);
        }
        let first = vowels[0].base;
        let second = vowels.get(1).map_or(0, |letter| letter.base);
        let index = match vowels.len() {
            1 => 0,
            2 if end < self.len => 1,
            2 if placement == Placement::Modern
                && matches!((first, second), (b'o', b'a' | b'e') | (b'u', b'y')) =>
            {
                1
            }
            2 => 0,
            _ => 1,
        };
        Some(start + index)
    }

    pub fn render(&self, placement: Placement) -> Rendered {
        let tone_position = if self.tone == Tone::None {
            None
        } else {
            self.tone_position(placement)
        };
        let mut rendered = Rendered {
            glyphs: [0; WORD_CAPACITY],
            len: self.len,
        };
        for (index, letter) in self.letters[..self.len].iter().enumerate() {
            let tone = if tone_position == Some(index) {
                self.tone
            } else {
                Tone::None
            };
            rendered.glyphs[index] = letter.glyph(tone);
        }
        rendered
    }

    pub fn backspace(&mut self, placement: Placement) -> bool {
        if self.overflow || self.is_empty() {
            return false;
        }
        if self.tone != Tone::None && self.tone_position(placement) == Some(self.len - 1) {
            self.tone = Tone::None;
        }
        self.len -= 1;
        self.last_key = 0;
        self.literal = false;
        if self.syllable().is_none() {
            self.tone = Tone::None;
        }
        true
    }

    fn append(&mut self, key: u8) -> bool {
        if self.len == WORD_CAPACITY {
            self.overflow = true;
            return false;
        }
        self.letters[self.len] = Letter::new(key);
        self.len += 1;
        true
    }

    fn tone_key(&mut self, tone: Tone, key: u8, repeated: bool) -> bool {
        if self.tone == tone && repeated {
            if !self.append(key) {
                return false;
            }
            self.tone = Tone::None;
            self.literal = true;
        } else {
            self.tone = tone;
        }
        true
    }

    fn shape_key(
        &mut self,
        start: usize,
        end: usize,
        shape: Shape,
        key: u8,
        repeated: bool,
    ) -> bool {
        let lower = key.to_ascii_lowercase();
        let vowels = &self.letters[start..end];
        let Some(offset) = vowels.iter().rposition(|letter| match shape {
            Shape::Circumflex => match lower {
                b'6' => matches!(letter.base, b'a' | b'e' | b'o'),
                _ => letter.base == lower,
            },
            Shape::Breve => letter.base == b'a',
            Shape::Horn => {
                matches!(letter.base, b'o' | b'u') || (lower == b'w' && letter.base == b'a')
            }
            _ => false,
        }) else {
            return false;
        };
        let offset = if shape == Shape::Horn
            && lower == b'w'
            && offset > 0
            && vowels[offset].base == b'a'
            && vowels[offset - 1].base == b'u'
        {
            offset - 1
        } else {
            offset
        };
        let letter = vowels[offset];
        let shape = if letter.base == b'a' && shape == Shape::Horn {
            Shape::Breve
        } else {
            shape
        };
        let pair = shape == Shape::Horn
            && letter.base == b'o'
            && offset > 0
            && vowels[offset - 1].base == b'u';
        let target = start + offset;
        let first = target - usize::from(pair);
        let remove =
            letter.shape == shape && (!pair || self.letters[first].shape == shape) && repeated;
        if remove && !self.append(key) {
            return false;
        }
        for letter in &mut self.letters[first..=target] {
            letter.shape = if remove { Shape::Plain } else { shape };
        }
        self.literal = remove;
        true
    }

    /// Returns false at a word boundary. The caller should pass that key through.
    pub fn key(&mut self, key: u8, method: Method) -> bool {
        let lower = key.to_ascii_lowercase();
        let repeated = self.last_key == lower;
        self.last_key = lower;
        if self.overflow {
            if key.is_ascii_alphanumeric() {
                return false;
            }
            self.clear();
            return false;
        }

        let stroke = match method {
            Method::Telex => b'd',
            Method::Vni => b'9',
        };
        if !self.literal
            && lower == stroke
            && self.len > 0
            && self.letters[0].base == b'd'
            && (method == Method::Vni || repeated)
        {
            if self.letters[0].shape == Shape::Stroke && repeated {
                if !self.append(key) {
                    return false;
                }
                self.letters[0].shape = Shape::Plain;
                self.literal = true;
            } else {
                self.letters[0].shape = Shape::Stroke;
            }
            return true;
        }

        let tone = match (method, lower) {
            (Method::Telex, b's') | (Method::Vni, b'1') => Some(Tone::Acute),
            (Method::Telex, b'f') | (Method::Vni, b'2') => Some(Tone::Grave),
            (Method::Telex, b'r') | (Method::Vni, b'3') => Some(Tone::Hook),
            (Method::Telex, b'x') | (Method::Vni, b'4') => Some(Tone::Tilde),
            (Method::Telex, b'j') | (Method::Vni, b'5') => Some(Tone::Dot),
            _ => None,
        };
        let shape = match (method, lower) {
            (Method::Telex, b'a' | b'e' | b'o') if repeated => Some(Shape::Circumflex),
            (Method::Telex, b'w') | (Method::Vni, b'7') => Some(Shape::Horn),
            (Method::Vni, b'6') => Some(Shape::Circumflex),
            (Method::Vni, b'8') => Some(Shape::Breve),
            _ => None,
        };
        let clean = matches!((method, lower), (Method::Telex, b'z') | (Method::Vni, b'0'));
        if !self.literal
            && clean
            && (self.tone != Tone::None
                || self.letters[..self.len]
                    .iter()
                    .any(|letter| letter.shape != Shape::Plain))
        {
            self.tone = Tone::None;
            for letter in &mut self.letters[..self.len] {
                letter.shape = Shape::Plain;
            }
            return true;
        }
        if !self.literal
            && (tone.is_some() || shape.is_some())
            && let Some((start, end)) = self.syllable()
            && self.valid_syllable(start, end)
        {
            if let Some(tone) = tone {
                return self.tone_key(tone, key, repeated);
            }
            if let Some(shape) = shape
                && self.shape_key(start, end, shape, key, repeated)
            {
                return true;
            }
        }
        if key.is_ascii_alphabetic() {
            self.append(key)
        } else {
            self.clear();
            false
        }
    }
}
