//! Case-insensitive matching of names.

/// Unicode simple case folding of one character.
pub fn fold_char(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let mut lower = c.to_lowercase();
    let (Some(lower), None) = (lower.next(), lower.next()) else {
        return c;
    };
    match lower {
        'ſ' => 's',
        'ς' => 'σ',
        'ϐ' => 'β',
        'ϑ' => 'θ',
        'ϕ' => 'φ',
        'ϖ' => 'π',
        'ϰ' => 'κ',
        'ϱ' => 'ρ',
        'ϵ' => 'ε',
        'ẛ' => 'ṡ',
        '\u{1FBE}' => 'ι',
        _ => lower,
    }
}

/// Append `name` case-folded into `out` without an intermediate allocation.
pub(crate) fn fold_case_into(name: &str, out: &mut String) {
    if name.is_ascii() {
        let start = out.len();
        out.push_str(name);
        // SAFETY: `name` is ASCII and `make_ascii_lowercase` preserves UTF-8.
        unsafe { out.as_bytes_mut()[start..].make_ascii_lowercase() };
        return;
    }
    out.extend(name.chars().map(fold_char));
}

/// Run `f` with the case-folded form of `name`, avoiding heap allocation for
/// short ASCII names.
pub(crate) fn with_folded_case<R>(name: &str, f: impl FnOnce(&str) -> R) -> R {
    if name.is_ascii() && name.len() <= 128 {
        let mut buf = [0u8; 128];
        let slice = &mut buf[..name.len()];
        slice.copy_from_slice(name.as_bytes());
        slice.make_ascii_lowercase();
        // SAFETY: ASCII bytes are valid UTF-8.
        let folded = unsafe { std::str::from_utf8_unchecked(slice) };
        return f(folded);
    }
    let owned = fold_case(name);
    f(&owned)
}

/// A name with every character case folded, for comparing names.
pub fn fold_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    fold_case_into(name, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_simply() {
        assert_eq!(fold_case("Spectral Γ"), "spectral γ");
        assert_eq!(fold_case("ΣΑΣ ς"), "σασ σ");
        assert_eq!(fold_case("ẞ"), "ß");
        assert_eq!(fold_case("İ"), "İ");
    }
}
