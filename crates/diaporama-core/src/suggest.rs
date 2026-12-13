//! Titres suggérés (D-41) : légende, mots-clés, lieu (métadonnées Lightroom), puis en dernier
//! recours le nom du fichier s'il a un sens. Fonctions pures, sans réseau ni analyse d'image ;
//! jamais de titre fondé sur la date seule.

use crate::metadata::PhotoMetadata;
use crate::source::sequence_number;
use crate::text::nfc;

/// Longueur maximale, en caractères, d'un titre tiré d'une légende (« … » compris).
pub const MAX_SUGGESTED_CHARS: usize = 80;
/// Nombre de mots-clés retenus.
const KEYWORDS_USED: usize = 3;

/// Propose un titre, ou `None` si les métadonnées n'ont ni légende, ni mot-clé utile, ni lieu
/// et si le nom du fichier ne dit rien (le nom n'est utilisé qu'en dernier recours).
pub fn suggest_title(meta: &PhotoMetadata, file_name: &str) -> Option<String> {
    if let Some(caption) = meta.description.as_deref().and_then(from_caption) {
        return Some(caption);
    }
    let location = meta
        .location
        .as_deref()
        .map(normalize_spaces)
        .filter(|l| !l.is_empty());
    let words = useful_keywords(&meta.keywords);
    if !words.is_empty() {
        let mut title = capitalize(&words.join(", "));
        if let Some(place) = location {
            title.push_str(" — ");
            title.push_str(&place);
        }
        return Some(title);
    }
    location.or_else(|| title_from_file_name(file_name))
}

fn normalize_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Première ligne ou phrase de la légende, espaces normalisés, tronquée proprement.
fn from_caption(raw: &str) -> Option<String> {
    let first_line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    let line = normalize_spaces(first_line);
    let sentence = first_sentence(&line);
    let text = sentence.trim();
    if text.is_empty() {
        return None;
    }
    Some(truncate_on_word(text, MAX_SUGGESTED_CHARS))
}

/// Coupe après le premier « . », « ! » ou « ? » suivi d'une espace (le point final est retiré
/// seulement s'il termine la phrase retenue).
fn first_sentence(line: &str) -> &str {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    for (k, (idx, c)) in chars.iter().enumerate() {
        if matches!(c, '.' | '!' | '?') && chars.get(k + 1).is_some_and(|(_, n)| n.is_whitespace())
        {
            let end = idx + c.len_utf8();
            let s = &line[..end];
            return if *c == '.' { &s[..s.len() - 1] } else { s };
        }
    }
    line.strip_suffix('.').unwrap_or(line)
}

fn truncate_on_word(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    // Place pour « … » : au plus `max - 1` caractères de texte.
    let kept: String = text.chars().take(max - 1).collect();
    let next_is_boundary = text.chars().nth(max - 1).is_some_and(char::is_whitespace);
    let cut = if next_is_boundary {
        kept.as_str()
    } else {
        match kept.rfind(char::is_whitespace) {
            Some(p) if p > 0 => &kept[..p],
            _ => kept.as_str(),
        }
    };
    let cut = cut
        .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':' | '-' | '—'));
    format!("{cut}…")
}

/// Les trois premiers mots-clés utiles : segment final des hiérarchies (`a|b`, `a > b`),
/// sans valeur purement numérique ni doublon.
fn useful_keywords(keywords: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for k in keywords {
        let last = k.rsplit(['|', '>']).next().unwrap_or(k);
        let word = normalize_spaces(last);
        if word.is_empty() || word.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if out.iter().any(|w| w.to_lowercase() == word.to_lowercase()) {
            continue;
        }
        out.push(word);
        if out.len() == KEYWORDS_USED {
            break;
        }
    }
    out
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// --- Titre tiré du nom de fichier -------------------------------------------------------------

const SEPARATORS: [char; 5] = [' ', '_', '-', '.', '+'];

fn is_sep(c: char) -> bool {
    SEPARATORS.contains(&c)
}

/// Suffixes de copie ou de retouche (minuscules), précédés d'un séparateur.
const COPY_WORDS: [&str; 14] = [
    "copie",
    "copy",
    "modifier",
    "modifié",
    "modifie",
    "edit",
    "final",
    "hdr",
    "pano",
    "enhanced",
    "nr",
    "améliorer",
    "ameliorer",
    "edited",
];

/// Préfixes de noms d'appareil ou d'outil (minuscules, mots séparés). Un préfixe seul n'est
/// reconnu que suivi de chiffres : « Photo de famille » reste un nom valable.
const DEVICE_PREFIXES: &[&[&str]] = &[
    &["img"],
    &["dscf"],
    &["dscn"],
    &["dsc"],
    &["mg"],
    &["p"],
    &["pxl"],
    &["mvimg"],
    &["gopr"],
    &["gx"],
    &["dji"],
    &["sam"],
    &["sdc"],
    &["cimg"],
    &["pict"],
    &["photo"],
    &["image"],
    &["screenshot"],
    &["capture", "d'écran"],
    &["capture", "d'ecran"],
    &["whatsapp", "image"],
    &["signal"],
    &["received"],
    &["fb", "img"],
    &["untitled"],
    &["sans", "titre"],
    &["export"],
    &["lr"],
];

/// Propose un titre d'après le nom du fichier, ou `None` s'il ne dit rien (numérotation du
/// club, nom d'appareil, date, identifiant…). Voir D-41.
pub fn title_from_file_name(file_name: &str) -> Option<String> {
    if sequence_number(file_name).is_some() {
        return None;
    }
    let name = nfc(file_name);
    let stem = match name.rsplit_once('.') {
        Some((s, e))
            if !s.is_empty()
                && (1..=5).contains(&e.chars().count())
                && e.chars().all(char::is_alphanumeric) =>
        {
            s
        }
        _ => name.as_str(),
    };
    if is_uuid(stem) {
        return None;
    }
    let mut cur = stem.trim_matches(is_sep);
    while let Some(next) = strip_suffix_once(cur) {
        cur = next.trim_end_matches(is_sep);
    }
    let spaced = if cur.contains(is_sep) {
        cur.chars()
            .map(|c| if is_sep(c) { ' ' } else { c })
            .collect()
    } else {
        split_camel_case(cur)
    };
    let mut words: Vec<&str> = spaced.split_whitespace().collect();
    loop {
        let dropped = if let Some(n) = device_prefix_len(&words) {
            n
        } else if let Some(n) = date_prefix_len(&words) {
            n
        } else {
            break;
        };
        words.drain(..dropped);
        while words.first().is_some_and(|w| is_number_code(w)) {
            words.remove(0);
        }
    }
    let text = words.join(" ");
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let non_space = text.chars().filter(|c| !c.is_whitespace()).count();
    if letters < 3 || digits * 2 > non_space || words.iter().any(|w| is_hex_id(w)) {
        return None;
    }
    Some(truncate_on_word(&capitalize(&text), MAX_SUGGESTED_CHARS))
}

/// Retire un suffixe de copie ou de retouche en fin de nom (`cur` sans séparateur final).
fn strip_suffix_once(cur: &str) -> Option<&str> {
    // « (2) »
    if let Some(inner) = cur.strip_suffix(')')
        && let Some(open) = inner.rfind('(')
    {
        let digits = &inner[open + 1..];
        let before = cur[..open].trim_end_matches(is_sep);
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && !before.is_empty() {
            return Some(&cur[..open]);
        }
    }
    // « -2 » ou « _2 » isolés, à la suite d'un texte.
    let digits = cur.bytes().rev().take_while(u8::is_ascii_digit).count();
    if (1..=2).contains(&digits) {
        let before = &cur[..cur.len() - digits];
        if let Some(text) = before.strip_suffix(['-', '_'])
            && text.chars().any(char::is_alphabetic)
        {
            return Some(text);
        }
    }
    // Mots de copie ou de retouche, précédés d'un séparateur.
    for word in COPY_WORDS {
        let n = word.chars().count();
        let Some((start, _)) = cur.char_indices().rev().nth(n - 1) else {
            continue;
        };
        let (before, tail) = cur.split_at(start);
        if tail.to_lowercase() == word
            && before.ends_with(is_sep)
            && !before.trim_end_matches(is_sep).is_empty()
        {
            return Some(before);
        }
    }
    None
}

/// Sépare un nom en CamelCase simple (« PontDeQuebec » → « Pont De Quebec »).
fn split_camel_case(s: &str) -> String {
    if !s.chars().next().is_some_and(char::is_uppercase) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 4);
    let mut prev_lower = false;
    for c in s.chars() {
        if prev_lower && c.is_uppercase() {
            out.push(' ');
        }
        prev_lower = c.is_lowercase();
        out.push(c);
    }
    out
}

fn is_digits(w: &str) -> bool {
    !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit())
}

/// Mot fait de chiffres, ou d'un « E » suivi de chiffres (`IMG_E1234`).
fn is_number_code(w: &str) -> bool {
    is_digits(w) || w.strip_prefix(['e', 'E']).is_some_and(is_digits)
}

fn normalize_word(w: &str) -> String {
    w.to_lowercase().replace('’', "'")
}

/// Nombre de mots du préfixe d'appareil en tête, s'il y en a un (suivi de chiffres ou seul).
fn device_prefix_len(words: &[&str]) -> Option<usize> {
    for prefix in DEVICE_PREFIXES {
        let k = prefix.len();
        if words.len() < k || !(0..k - 1).all(|i| normalize_word(words[i]) == prefix[i]) {
            continue;
        }
        let last = normalize_word(words[k - 1]);
        let Some(rest) = last.strip_prefix(prefix[k - 1]) else {
            continue;
        };
        if !rest.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if !rest.is_empty() {
            return Some(k);
        }
        match words.get(k) {
            None => return Some(k),
            Some(next)
                if next.starts_with(|c: char| c.is_ascii_digit()) || is_number_code(next) =>
            {
                return Some(k);
            }
            _ => {}
        }
    }
    None
}

fn valid_date(year: &str, month: &str, day: &str) -> bool {
    let n = |s: &str| s.parse::<u32>().unwrap_or(0);
    (1900..=2100).contains(&n(year)) && (1..=12).contains(&n(month)) && (1..=31).contains(&n(day))
}

/// Nombre de mots de la date en tête : `AAAAMMJJ[hhmmss…]`, `AAAA MM JJ` ou `JJ MM AAAA`.
fn date_prefix_len(words: &[&str]) -> Option<usize> {
    let first = *words.first()?;
    if is_digits(first) && first.len() >= 8 && valid_date(&first[..4], &first[4..6], &first[6..8]) {
        return Some(1);
    }
    let [a, b, c, ..] = words else { return None };
    if ![a, b, c].iter().all(|w| is_digits(w)) {
        return None;
    }
    let ymd = a.len() == 4 && b.len() == 2 && c.len() == 2 && valid_date(a, b, c);
    let dmy = a.len() == 2 && b.len() == 2 && c.len() == 4 && valid_date(c, b, a);
    (ymd || dmy).then_some(3)
}

/// Forme `8-4-4-4-12` de caractères hexadécimaux.
fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Identifiant hexadécimal : au moins 8 caractères hexa, avec chiffres et lettres.
fn is_hex_id(w: &str) -> bool {
    w.len() >= 8
        && w.bytes().all(|b| b.is_ascii_hexdigit())
        && w.bytes().any(|b| b.is_ascii_digit())
        && w.bytes().any(|b| b.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Appel avec un nom de fichier sans sens (numérotation du club) : le dernier recours est inerte.
    fn st(m: &PhotoMetadata) -> Option<String> {
        suggest_title(m, "0001.jpg")
    }

    fn meta(description: Option<&str>, keywords: &[&str], location: Option<&str>) -> PhotoMetadata {
        PhotoMetadata {
            description: description.map(str::to_string),
            keywords: keywords.iter().map(|s| s.to_string()).collect(),
            location: location.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn caption_wins_and_keeps_first_sentence() {
        let m = meta(
            Some("Brume sur le lac. Pris au lever du jour."),
            &["lac"],
            Some("Alma"),
        );
        assert_eq!(st(&m).as_deref(), Some("Brume sur le lac"));
    }

    #[test]
    fn caption_first_line_and_spaces_normalized() {
        let m = meta(
            Some("\n  Héron   bleu \t au  matin \nDeuxième ligne"),
            &[],
            None,
        );
        assert_eq!(st(&m).as_deref(), Some("Héron bleu au matin"));
    }

    #[test]
    fn caption_keeps_question_and_exclamation() {
        let m = meta(Some("Quel beau jour ! Vraiment."), &[], None);
        assert_eq!(st(&m).as_deref(), Some("Quel beau jour !"));
        let m = meta(Some("Où est-il? Là."), &[], None);
        assert_eq!(st(&m).as_deref(), Some("Où est-il?"));
    }

    #[test]
    fn long_caption_is_cut_on_a_word() {
        let long = "mot ".repeat(40);
        let t = st(&meta(Some(&long), &[], None)).unwrap();
        assert!(t.ends_with('…'));
        assert!(t.chars().count() <= MAX_SUGGESTED_CHARS);
        assert!(!t.trim_end_matches('…').ends_with(' '));
        assert!(t.trim_end_matches('…').split(' ').all(|w| w == "mot"));
        // Un seul mot interminable : coupé net.
        let one = "x".repeat(200);
        let t = st(&meta(Some(&one), &[], None)).unwrap();
        assert_eq!(t.chars().count(), MAX_SUGGESTED_CHARS);
    }

    #[test]
    fn caption_of_exactly_max_is_untouched() {
        let s = "a".repeat(MAX_SUGGESTED_CHARS);
        assert_eq!(st(&meta(Some(&s), &[], None)).unwrap(), s);
    }

    #[test]
    fn empty_caption_falls_back_to_keywords() {
        let m = meta(Some("   \n "), &["lac", "brume"], None);
        assert_eq!(st(&m).as_deref(), Some("Lac, brume"));
    }

    #[test]
    fn keywords_first_three_with_location() {
        let m = meta(
            None,
            &["héron", "oiseau", "matin", "eau"],
            Some("Quai, Alma"),
        );
        assert_eq!(st(&m).as_deref(), Some("Héron, oiseau, matin — Quai, Alma"));
    }

    #[test]
    fn hierarchical_numeric_and_duplicate_keywords() {
        let m = meta(
            None,
            &[
                "Lieux|Québec|Saguenay",
                "2024",
                "Faune > Oiseaux",
                "saguenay",
                "Été",
            ],
            None,
        );
        assert_eq!(st(&m).as_deref(), Some("Saguenay, Oiseaux, Été"));
    }

    #[test]
    fn only_numeric_keywords_and_no_location_gives_none() {
        assert_eq!(st(&meta(None, &["2024", "123"], None)), None);
    }

    #[test]
    fn numeric_keywords_with_location_gives_location() {
        assert_eq!(
            st(&meta(None, &["2024"], Some("Alma"))).as_deref(),
            Some("Alma")
        );
    }

    #[test]
    fn only_location() {
        assert_eq!(
            st(&meta(None, &[], Some("Quai, Alma"))).as_deref(),
            Some("Quai, Alma")
        );
    }

    #[test]
    fn nothing_gives_none_and_never_the_date() {
        assert_eq!(st(&PhotoMetadata::default()), None);
        let m = PhotoMetadata {
            title: Some("Titre".into()),
            creator: Some("Auteur".into()),
            ..Default::default()
        };
        assert_eq!(st(&m), None);
    }

    fn name(n: &str) -> Option<String> {
        title_from_file_name(n)
    }

    #[test]
    fn file_name_is_last_resort() {
        let nothing = PhotoMetadata::default();
        assert_eq!(
            suggest_title(&nothing, "Pont-de-Québec.jpg").as_deref(),
            Some("Pont de Québec")
        );
        let m = meta(Some("Légende"), &[], None);
        assert_eq!(
            suggest_title(&m, "Pont-de-Québec.jpg").as_deref(),
            Some("Légende")
        );
        let m = meta(None, &["lac"], None);
        assert_eq!(
            suggest_title(&m, "Pont-de-Québec.jpg").as_deref(),
            Some("Lac")
        );
        let m = meta(None, &[], Some("Alma"));
        assert_eq!(
            suggest_title(&m, "Pont-de-Québec.jpg").as_deref(),
            Some("Alma")
        );
        assert_eq!(suggest_title(&nothing, "0001.jpg"), None);
    }

    #[test]
    fn meaningless_file_names_give_none() {
        for n in [
            "0001.jpg",
            "12345.jpeg",
            "1234.jpg",
            "IMG_1234.jpg",
            "img_1234.JPG",
            "IMG_E1234.jpg",
            "IMG1234.jpg",
            "DSC_0001.JPG",
            "DSC0001.jpg",
            "DSCF1234.jpg",
            "DSCN1234.jpg",
            "_DSC1234.jpg",
            "_MG_1234.jpg",
            "P1010001.jpg",
            "PXL_20240612_153012345.jpg",
            "MVIMG_20240612_153012.jpg",
            "GOPR0001.jpg",
            "GX010001.jpg",
            "DJI_0001.jpg",
            "SAM_1234.jpg",
            "SDC10001.jpg",
            "CIMG1234.jpg",
            "PICT0001.jpg",
            "Photo 12.jpg",
            "Photo.jpg",
            "Image (3).jpg",
            "Screenshot 2024-06-12.png",
            "Screenshot_2024-06-12_at_10.30.00.png",
            "Capture d’écran 2024-06-12 à 10.30.00.png",
            "Capture d'écran 2024-06-12.png",
            "WhatsApp Image 2024-06-12 at 10.30.00.jpg",
            "signal-2024-06-12-15-30-12.jpg",
            "received_123456789.jpg",
            "FB_IMG_1234567890.jpg",
            "Untitled.jpg",
            "Untitled-1.jpg",
            "Sans titre.jpg",
            "export.jpg",
            "LR_001.jpg",
            "20240612_153012.jpg",
            "2024-06-12 15.30.12.jpg",
            "20240612.jpg",
            "123_456.jpg",
            "a1.jpg",
            "ab.jpg",
            "s3.jpg",
            "12ab.jpg",
            "a3f9c2d1e7b4.jpg",
            "123e4567-e89b-12d3-a456-426614174000.jpg",
            "123E4567-E89B-12D3-A456-426614174000.jpg",
            "IMG_1234 copie.jpg",
        ] {
            assert_eq!(name(n), None, "{n}");
        }
    }

    #[test]
    fn meaningful_file_names_give_a_title() {
        for (n, expected) in [
            ("Pont-de-Québec.jpg", "Pont de Québec"),
            (
                "coucher_de_soleil_Percé-Modifier.jpg",
                "Coucher de soleil Percé",
            ),
            ("Héron (2).jpg", "Héron"),
            ("héron bleu.JPG", "Héron bleu"),
            ("IMG_1234 Coucher de soleil.jpg", "Coucher de soleil"),
            ("IMG_E1234 Coucher de soleil.jpg", "Coucher de soleil"),
            ("2024-06-12 Marché Jean-Talon.jpg", "Marché Jean Talon"),
            ("20240612 Pont de Québec.jpg", "Pont de Québec"),
            ("20240612_153012_Pont.jpg", "Pont"),
            ("12-06-2024 Pont.jpg", "Pont"),
            ("PontDeQuebec.jpg", "Pont De Quebec"),
            ("Photo de famille.jpg", "Photo de famille"),
            ("Quai.v2.jpg", "Quai v2"),
            ("Chute+Montmorency.jpg", "Chute Montmorency"),
            ("Lac_Saint-Jean_2.jpg", "Lac Saint Jean"),
            ("Barque-Edit.jpg", "Barque"),
            ("barque_edit.jpg", "Barque"),
            ("Barque-HDR-Pano.jpg", "Barque"),
            ("Barque Final Final.jpg", "Barque"),
            ("Barque-Modifié.jpg", "Barque"),
            ("Barque-Modifier-2.jpg", "Barque"),
            ("Barque-Améliorer-NR.jpg", "Barque"),
            ("Barque - Copie (1).jpg", "Barque"),
            ("Barque copy.jpg", "Barque"),
            ("Sam et Léa.jpg", "Sam et Léa"),
        ] {
            assert_eq!(name(n).as_deref(), Some(expected), "{n}");
        }
    }

    #[test]
    fn file_name_is_normalized_to_nfc() {
        let nfd = "Heron-de-Que\u{301}bec.jpg";
        assert_eq!(name(nfd).as_deref(), Some("Heron de Québec"));
        assert!(name(nfd).unwrap().contains('\u{e9}'));
    }

    #[test]
    fn long_file_name_is_cut_on_a_word() {
        let long = format!("{}.jpg", "mot-".repeat(40));
        let t = name(&long).unwrap();
        assert!(t.ends_with('…') && t.chars().count() <= MAX_SUGGESTED_CHARS);
    }

    #[test]
    fn file_name_without_extension_or_odd_extension() {
        assert_eq!(name("Pont de Québec").as_deref(), Some("Pont de Québec"));
        assert_eq!(name("Pont.png").as_deref(), Some("Pont"));
    }
}
