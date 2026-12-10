use vietkey_hmd::vietnamese::{Method, Placement, WORD_CAPACITY, Word};

fn render(word: &Word, placement: Placement) -> String {
    String::from_utf16(word.render(placement).as_slice()).unwrap()
}

fn type_text(input: &str, method: Method, placement: Placement) -> String {
    let mut word = Word::default();
    let mut output = String::new();
    let mut cursor = 0;

    for key in input.bytes() {
        let previous = word.render(placement);
        let handled = word.key(key, method);
        let next = word.render(placement);
        if !handled || previous.equals_after_key(&next, key) {
            output.push(char::from(key));
        } else {
            let edit = previous.edit_to(&next);
            for _ in 0..edit.erase {
                output.pop();
            }
            output.push_str(&String::from_utf16(edit.insert).unwrap());
        }
        if !handled {
            cursor = output.len();
        } else if previous.as_slice().len() < WORD_CAPACITY {
            assert_eq!(&output[cursor..], render(&word, placement), "{input}");
        }
    }
    output
}

#[test]
fn telex_builds_vietnamese_words_in_unicode() {
    let cases = [
        ("Tooi gox tieengs Vieetj.", "Tôi gõ tiếng Việt."),
        ("DDuwowngf phoos", "Đường phố"),
        ("xin chaof", "xin chào"),
        ("quyeets ddinhj", "quyết định"),
        ("quowr gif", "quở gì"),
        ("gias gieengs gif gifn", "giá giếng gì gìn"),
        ("nguwowif", "người"),
        ("chuwax", "chữa"),
        ("muawf", "mừa"),
        ("muwaf", "mừa"),
        ("khuyur", "khuỷu"),
        ("hoaf hoafn", "hòa hoàn"),
        ("suwcs khoer", "sức khỏe"),
        ("dduowcj", "được"),
        ("TRUWOWNGF", "TRƯỜNG"),
        ("Ngoaij nguwx", "Ngoại ngữ"),
        ("bieeur tts", "biểu tts"),
        ("tieesng tuyeeen", "tiếng tuyeen"),
        ("tieefngs", "tiếng"),
    ];
    for (input, expected) in cases {
        assert_eq!(
            type_text(input, Method::Telex, Placement::Classic),
            expected,
            "{input}"
        );
    }
}

#[test]
fn vni_supports_all_modifier_digits() {
    let cases = [
        ("To6i go4 tie6ng1 Vie6t5.", "Tôi gõ tiếng Việt."),
        ("d9u7o7ng2 pho6 4", "đường phô 4"),
        ("ma1 ma2 ma3 ma4 ma5", "má mà mả mã mạ"),
        ("TRA8NG a61n", "TRĂNG ấn"),
        ("d9uoc75", "được"),
        ("le65 c9 2026", "lệ c9 2026"),
        ("quy1 quo6c1", "quý quốc"),
        ("tie6ng10", "tieng"),
    ];
    for (input, expected) in cases {
        assert_eq!(
            type_text(input, Method::Vni, Placement::Classic),
            expected,
            "{input}"
        );
    }
}

#[test]
fn placement_setting_only_changes_open_oa_oe_uy() {
    let text = "hoaf khoer thuyr hoafn tuyeets chaof";
    assert_eq!(
        type_text(text, Method::Telex, Placement::Classic),
        "hòa khỏe thủy hoàn tuyết chào"
    );
    assert_eq!(
        type_text(text, Method::Telex, Placement::Modern),
        "hoà khoẻ thuỷ hoàn tuyết chào"
    );
}

#[test]
fn repeated_modifiers_can_be_typed_literally() {
    assert_eq!(
        type_text(
            "ass ooo ddd aww tieengsz hello",
            Method::Telex,
            Placement::Classic
        ),
        "as oo dd aw tieng hello"
    );
    assert_eq!(
        type_text("a11 o77 d99", Method::Vni, Placement::Classic),
        "a1 o7 d9"
    );
}

#[test]
fn backspace_recomputes_tone_and_preserves_common_prefix() {
    let mut word = Word::default();
    for key in b"hoafn" {
        word.key(*key, Method::Telex);
    }
    let before = word.render(Placement::Classic);
    assert!(word.backspace(Placement::Classic));
    let after = word.render(Placement::Classic);
    assert_eq!(render(&word, Placement::Classic), "hòa");
    assert!(!before.equals_after_backspace(&after));
    let edit = before.edit_to(&after);
    assert_eq!(edit.erase, 3);
    assert_eq!(String::from_utf16(edit.insert).unwrap(), "òa");
}

#[test]
fn backspace_of_the_accented_letter_removes_its_tone() {
    let mut word = Word::default();
    for &key in b"hoaf" {
        word.key(key, Method::Telex);
    }
    assert_eq!(render(&word, Placement::Modern), "hoà");
    assert!(word.backspace(Placement::Modern));
    assert_eq!(render(&word, Placement::Modern), "ho");
}

#[test]
fn long_words_pass_through_until_the_next_boundary() {
    let input = format!("{}as tieengs", "b".repeat(100));
    assert_eq!(
        type_text(&input, Method::Telex, Placement::Classic),
        format!("{}as tiếng", "b".repeat(100))
    );
}
