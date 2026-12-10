//! Text clean-up before comparing.

use evaluate::normalize::{collapse_whitespace, lowercase, squad, without_articles};

#[test]
fn squad_matches_the_official_script() {
    // Each expected value is what SQuAD's normalize_answer returns.
    for (text, expected) in [
        ("The Eiffel Tower!", "eiffel tower"),
        ("  a  CAT, an Owl; the end. ", "cat owl end"),
        ("theatre then", "theatre then"),
        ("Saint-Étienne's café", "saintétiennes café"),
        ("the_end a1 a.b", "theend a1 ab"),
        ("Ünder THE «sea»", "ünder «sea»"),
        ("€the price", "€ price"),
        ("année", "année"),
    ] {
        assert_eq!(squad(text), expected, "{text:?}");
    }
}

#[test]
fn articles_go_only_as_whole_words() {
    assert_eq!(
        without_articles("a theme and an anthem"),
        "  theme and   anthem"
    );
    assert_eq!(without_articles("Then the"), "Then  ");
}

#[test]
fn each_step_does_only_its_own_part() {
    assert_eq!(lowercase("The  Cat."), "the  cat.");
    assert_eq!(collapse_whitespace("\tThe  Cat. \n"), "The Cat.");
    assert_eq!(collapse_whitespace(""), "");
    assert_eq!(squad(""), "");
}
