/// International Morse code lookup table.
/// Includes A-Z, 0-9, Spanish Ñ, and common punctuation.
const MORSE_TABLE: &[(char, &str)] = &[
    // Letters
    ('A', ".-"),
    ('B', "-..."),
    ('C', "-.-."),
    ('D', "-.."),
    ('E', "."),
    ('F', "..-."),
    ('G', "--."),
    ('H', "...."),
    ('I', ".."),
    ('J', ".---"),
    ('K', "-.-"),
    ('L', ".-.."),
    ('M', "--"),
    ('N', "-."),
    ('Ñ', "--.--"),
    ('O', "---"),
    ('P', ".--."),
    ('Q', "--.-"),
    ('R', ".-."),
    ('S', "..."),
    ('T', "-"),
    ('U', "..-"),
    ('V', "...-"),
    ('W', ".--"),
    ('X', "-..-"),
    ('Y', "-.--"),
    ('Z', "--.."),
    // Digits
    ('0', "-----"),
    ('1', ".----"),
    ('2', "..---"),
    ('3', "...--"),
    ('4', "....-"),
    ('5', "....."),
    ('6', "-...."),
    ('7', "--..."),
    ('8', "---.."),
    ('9', "----."),
    // Punctuation
    ('.', ".-.-.-"),
    (',', "--..--"),
    ('?', "..--.."),
    ('\'', ".----."),
    ('!', "-.-.--"),
    ('/', "-..-."),
    ('(', "-.--."),
    (')', "-.--.-"),
    ('&', ".-..."),
    (':', "---..."),
    (';', "-.-.-."),
    ('=', "-...-"),
    ('+', ".-.-."),
    ('-', "-....-"),
    ('_', "..--.-"),
    ('"', ".-..-."),
    ('$', "...-..-"),
    ('@', ".--.-."),
];

/// Decodes a single Morse code sequence (e.g., `".-"` -> `'A'`).
/// Returns `'?'` if the sequence is not recognized.
pub fn decode_symbol(code: &str) -> char {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return '?';
    }
    for &(ch, pattern) in MORSE_TABLE {
        if pattern == trimmed {
            return ch;
        }
    }
    '?'
}

/// Normalizes Spanish accented vowels to their ASCII base letters while preserving `Ñ`.
pub(crate) fn normalize_char(ch: char) -> char {
    match ch {
        'Á' | 'À' | 'Ä' | 'Â' | 'á' | 'à' | 'ä' | 'â' => 'A',
        'É' | 'È' | 'Ë' | 'Ê' | 'é' | 'è' | 'ë' | 'ê' => 'E',
        'Í' | 'Ì' | 'Ï' | 'Î' | 'í' | 'ì' | 'ï' | 'î' => 'I',
        'Ó' | 'Ò' | 'Ö' | 'Ô' | 'ó' | 'ò' | 'ö' | 'ô' => 'O',
        'Ú' | 'Ù' | 'Ü' | 'Û' | 'ú' | 'ù' | 'ü' | 'û' => 'U',
        'ñ' | 'Ñ' => 'Ñ',
        other => other.to_ascii_uppercase(),
    }
}

/// Encodes a single character to its Morse sequence.
/// Case-insensitive; maps accented Spanish vowels to unaccented equivalents while keeping `Ñ`.
pub fn encode_char(ch: char) -> Option<&'static str> {
    let normalized = normalize_char(ch);
    for &(table_ch, pattern) in MORSE_TABLE {
        if table_ch == normalized {
            return Some(pattern);
        }
    }
    None
}

/// Encodes a full text string to Morse code.
/// Letters are separated by a single space and words by `" / "`.
pub fn encode_text(text: &str) -> String {
    let mut words_out = Vec::new();
    for word in text.split_whitespace() {
        let mut letters_out = Vec::new();
        for ch in word.chars() {
            if let Some(code) = encode_char(ch) {
                letters_out.push(code);
            }
        }
        if !letters_out.is_empty() {
            words_out.push(letters_out.join(" "));
        }
    }
    words_out.join(" / ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_letters_digits_punctuation() {
        for &(ch, pattern) in MORSE_TABLE {
            assert_eq!(encode_char(ch), Some(pattern), "encode failed for {ch}");
            assert_eq!(
                decode_symbol(pattern),
                ch,
                "decode failed for {pattern} (expected {ch})"
            );
        }
    }

    #[test]
    fn handles_spanish_characters_and_case() {
        assert_eq!(encode_char('ñ'), Some("--.--"));
        assert_eq!(encode_char('Ñ'), Some("--.--"));
        assert_eq!(decode_symbol("--.--"), 'Ñ');
        assert_eq!(encode_char('á'), Some(".-"));
        assert_eq!(encode_char('É'), Some("."));
        assert_eq!(encode_char('í'), Some(".."));
        assert_eq!(encode_char('ó'), Some("---"));
        assert_eq!(encode_char('ü'), Some("..-"));
        assert_eq!(
            encode_text("Hola niño"),
            ".... --- .-.. .- / -. .. --.-- ---"
        );
    }

    #[test]
    fn unknown_symbol_returns_question_mark() {
        assert_eq!(decode_symbol("........"), '?');
        assert_eq!(decode_symbol(""), '?');
        assert_eq!(encode_char('~'), None);
    }

    #[test]
    fn encode_sos() {
        assert_eq!(encode_text("SOS"), "... --- ...");
    }
}
