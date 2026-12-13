//! Métadonnées d'une photo exportée par Lightroom (E12) : titre (`dc:title`), auteur
//! (`dc:creator`), légende (`dc:description`), mots-clés (`dc:subject`) et lieu
//! (`Iptc4xmpCore:Location`, `photoshop:City`) lus dans le paquet XMP (APP1), avec repli sur l'IPTC IIM (APP13, ensemble
//! Photoshop 8BIM `0x0404`), et détection d'un profil colorimétrique ICC (APP2) qui n'est pas
//! sRGB.
//!
//! Seuls les segments d'en-tête du JPEG sont lus (jamais les données d'image). Les entrées sont
//! hostiles par hypothèse : aucune panique, aucune allocation non bornée (§9.3), aucun texte
//! interprété. Le XML est lu par un analyseur minimal écrit à la main : pas de définition
//! d'entités (donc pas d'expansion), pas de récursion.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

/// Taille maximale d'un paquet XMP lu (§9.3).
pub const MAX_XMP_BYTES: usize = 1_000_000;
/// Longueur maximale d'une chaîne de métadonnées, en caractères (§9.3).
pub const MAX_STRING_CHARS: usize = 1_000;
/// Nombre maximal de segments JPEG parcourus avant le début de l'image.
const MAX_SEGMENTS: usize = 256;
/// Taille maximale cumulée des morceaux de profil ICC conservés.
const MAX_ICC_BYTES: usize = 4_000_000;

const XMP_HEADER: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
const ICC_HEADER: &[u8] = b"ICC_PROFILE\0";
const PHOTOSHOP_HEADER: &[u8] = b"Photoshop 3.0\0";
const DC_NAMESPACE: &str = "http://purl.org/dc/elements/1.1/";
const PHOTOSHOP_NAMESPACE: &str = "http://ns.adobe.com/photoshop/1.0/";
const IPTC_CORE_NAMESPACE: &str = "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/";
/// Nombre maximal de mots-clés conservés par photo (§9.3).
pub const MAX_KEYWORDS: usize = 64;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhotoMetadata {
    /// Titre de la photo (XMP `dc:title`, sinon IPTC 2:05), nettoyé.
    pub title: Option<String>,
    /// Auteur (XMP `dc:creator`, sinon IPTC 2:80) ; plusieurs auteurs sont joints par « , ».
    pub creator: Option<String>,
    /// Vrai si un profil ICC est présent et que sa description ne contient pas « sRGB ».
    pub non_srgb: bool,
    /// Description du profil ICC, si un profil est présent et lisible.
    pub icc_description: Option<String>,
    /// Légende (XMP `dc:description`, sinon IPTC 2:120), nettoyée.
    pub description: Option<String>,
    /// Mots-clés (XMP `dc:subject`, sinon IPTC 2:25) : au plus [`MAX_KEYWORDS`], nettoyés,
    /// sans doublon (casse ignorée), ordre conservé.
    pub keywords: Vec<String>,
    /// Lieu « Sous-lieu, Ville » (XMP `Iptc4xmpCore:Location` et `photoshop:City`, sinon IPTC
    /// 2:92 et 2:90), ou l'un des deux.
    pub location: Option<String>,
}

/// Champs textuels lus dans le paquet XMP.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XmpFields {
    pub title: Option<String>,
    pub creator: Option<String>,
    pub description: Option<String>,
    pub keywords: Vec<String>,
    pub sublocation: Option<String>,
    pub city: Option<String>,
}

/// Champs textuels lus dans l'IPTC IIM.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IimFields {
    pub title: Option<String>,
    pub creator: Option<String>,
    pub description: Option<String>,
    pub keywords: Vec<String>,
    pub sublocation: Option<String>,
    pub city: Option<String>,
}

/// Nettoie, dédoublonne (casse ignorée) et borne une liste de mots-clés.
fn normalize_keywords<I: IntoIterator<Item = String>>(raw: I) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for k in raw {
        if out.len() >= MAX_KEYWORDS {
            break;
        }
        if let Some(k) = clean_string(&k)
            && seen.insert(k.to_lowercase())
        {
            out.push(k);
        }
    }
    out
}

/// Compose « Sous-lieu, Ville » sans doublon, ou l'un des deux.
fn compose_location(sub: Option<&str>, city: Option<&str>) -> Option<String> {
    match (sub, city) {
        (Some(s), Some(c)) if s.to_lowercase() == c.to_lowercase() => Some(s.to_string()),
        (Some(s), Some(c)) => clean_string(&format!("{s}, {c}")),
        (Some(s), None) => Some(s.to_string()),
        (None, Some(c)) => Some(c.to_string()),
        (None, None) => None,
    }
}

/// Lit les métadonnées d'un fichier JPEG (en-tête seulement).
pub fn read_file(path: &Path) -> std::io::Result<PhotoMetadata> {
    let file = std::fs::File::open(path)?;
    Ok(read_from(std::io::BufReader::new(file)))
}

/// Lit les métadonnées d'un flux JPEG. Ne panique jamais ; un flux invalide ou tronqué donne
/// les métadonnées trouvées avant l'erreur (souvent aucune).
pub fn read_from<R: Read>(mut reader: R) -> PhotoMetadata {
    let mut found = Found::default();
    let _ = scan_segments(&mut reader, &mut found);
    found.finish()
}

/// Lit les métadonnées d'un JPEG en mémoire.
pub fn read_bytes(bytes: &[u8]) -> PhotoMetadata {
    read_from(bytes)
}

#[derive(Default)]
struct Found {
    xmp: Option<XmpFields>,
    iptc: Option<IimFields>,
    icc_chunks: BTreeMap<u8, Vec<u8>>,
    icc_bytes: usize,
}

impl Found {
    fn finish(self) -> PhotoMetadata {
        let (icc_description, non_srgb) = if self.icc_chunks.is_empty() {
            (None, false)
        } else {
            let profile: Vec<u8> = self.icc_chunks.into_values().flatten().collect();
            let desc = icc_description(&profile);
            let is_srgb = match &desc {
                Some(d) => d.to_ascii_lowercase().contains("srgb"),
                // Description illisible : on cherche « sRGB » n'importe où dans le profil.
                None => contains_srgb(&profile),
            };
            (desc, !is_srgb)
        };
        let xmp = self.xmp.unwrap_or_default();
        let iptc = self.iptc.unwrap_or_default();
        let xmp_location = compose_location(xmp.sublocation.as_deref(), xmp.city.as_deref());
        let iptc_location = compose_location(iptc.sublocation.as_deref(), iptc.city.as_deref());
        PhotoMetadata {
            title: xmp.title.or(iptc.title),
            creator: xmp.creator.or(iptc.creator),
            non_srgb,
            icc_description,
            description: xmp.description.or(iptc.description),
            keywords: if xmp.keywords.is_empty() {
                iptc.keywords
            } else {
                xmp.keywords
            },
            location: xmp_location.or(iptc_location),
        }
    }
}

fn read_u8<R: Read>(r: &mut R) -> Option<u8> {
    let mut b = [0u8; 1];
    r.read_exact(&mut b).ok()?;
    Some(b[0])
}

fn read_payload<R: Read>(r: &mut R, len: u64) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    r.by_ref().take(len).read_to_end(&mut buf).ok()?;
    (buf.len() as u64 == len).then_some(buf)
}

fn skip<R: Read>(r: &mut R, len: u64) -> Option<()> {
    let copied = std::io::copy(&mut r.by_ref().take(len), &mut std::io::sink()).ok()?;
    (copied == len).then_some(())
}

fn scan_segments<R: Read>(r: &mut R, found: &mut Found) -> Option<()> {
    let mut soi = [0u8; 2];
    r.read_exact(&mut soi).ok()?;
    if soi != [0xFF, 0xD8] {
        return None;
    }
    for _ in 0..MAX_SEGMENTS {
        if read_u8(r)? != 0xFF {
            return None;
        }
        let mut marker = read_u8(r)?;
        while marker == 0xFF {
            marker = read_u8(r)?;
        }
        match marker {
            0x00 => return None,
            // Marqueurs sans longueur.
            0x01 | 0xD0..=0xD8 => continue,
            // Fin d'image, ou début des données : plus de métadonnées d'en-tête.
            0xD9 | 0xDA => return Some(()),
            _ => {}
        }
        let mut len = [0u8; 2];
        r.read_exact(&mut len).ok()?;
        let len = u16::from_be_bytes(len) as u64;
        if len < 2 {
            return None;
        }
        let payload_len = len - 2;
        match marker {
            0xE1 | 0xE2 | 0xED => {
                let payload = read_payload(r, payload_len)?;
                handle_segment(marker, &payload, found);
            }
            _ => skip(r, payload_len)?,
        }
    }
    Some(())
}

fn handle_segment(marker: u8, payload: &[u8], found: &mut Found) {
    match marker {
        0xE1 => {
            if let Some(xmp) = payload.strip_prefix(XMP_HEADER)
                && found.xmp.is_none()
            {
                found.xmp = Some(parse_xmp_fields_bytes(xmp));
            }
        }
        0xE2 => {
            if let Some(rest) = payload.strip_prefix(ICC_HEADER)
                && rest.len() >= 2
                && found.icc_bytes + rest.len() <= MAX_ICC_BYTES
            {
                found.icc_bytes += rest.len() - 2;
                found
                    .icc_chunks
                    .entry(rest[0])
                    .or_insert_with(|| rest[2..].to_vec());
            }
        }
        0xED => {
            if found.iptc.is_none()
                && let Some(fields) = parse_photoshop_iptc(payload)
            {
                found.iptc = Some(fields);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------------
// Nettoyage commun

/// Nettoie une chaîne de métadonnées : caractères de contrôle remplacés par des espaces, NFC,
/// espaces de bord retirés, troncature à [`MAX_STRING_CHARS`] caractères ; vide → `None`.
pub fn clean_string(raw: &str) -> Option<String> {
    let replaced: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let normalized = crate::text::nfc(&replaced);
    let truncated: String = normalized.trim().chars().take(MAX_STRING_CHARS).collect();
    let truncated = truncated.trim();
    (!truncated.is_empty()).then(|| truncated.to_string())
}

// ---------------------------------------------------------------------------------------------
// XMP

/// Extrait `(titre, auteur)` d'un paquet XMP (octets UTF-8 ; les octets invalides sont
/// remplacés). Un paquet de plus de [`MAX_XMP_BYTES`] est ignoré.
pub fn parse_xmp_bytes(xmp: &[u8]) -> (Option<String>, Option<String>) {
    let f = parse_xmp_fields_bytes(xmp);
    (f.title, f.creator)
}

/// Extrait tous les champs lus d'un paquet XMP (octets UTF-8 ; octets invalides remplacés).
pub fn parse_xmp_fields_bytes(xmp: &[u8]) -> XmpFields {
    if xmp.len() > MAX_XMP_BYTES {
        return XmpFields::default();
    }
    parse_xmp_fields(&String::from_utf8_lossy(xmp))
}

/// Extrait `(titre, auteur)` d'un paquet XMP déjà décodé : formes élément (`rdf:Alt` /
/// `rdf:Seq`) et attribut.
pub fn parse_xmp(xml: &str) -> (Option<String>, Option<String>) {
    let f = parse_xmp_fields(xml);
    (f.title, f.creator)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Title = 0,
    Creator = 1,
    Description = 2,
    Subject = 3,
    Location = 4,
    City = 5,
}

const FIELD_COUNT: usize = 6;

/// Extrait titre, auteur, légende, mots-clés, sous-lieu et ville d'un paquet XMP déjà décodé :
/// formes élément (`rdf:Alt` / `rdf:Seq` / `rdf:Bag`) et attribut.
pub fn parse_xmp_fields(xml: &str) -> XmpFields {
    if xml.len() > MAX_XMP_BYTES {
        return XmpFields::default();
    }
    let dc = ns_prefix(xml, DC_NAMESPACE, "dc");
    let ps = ns_prefix(xml, PHOTOSHOP_NAMESPACE, "photoshop");
    let iptc = ns_prefix(xml, IPTC_CORE_NAMESPACE, "Iptc4xmpCore");
    let specs: [(String, Field); FIELD_COUNT] = [
        (format!("{dc}:title"), Field::Title),
        (format!("{dc}:creator"), Field::Creator),
        (format!("{dc}:description"), Field::Description),
        (format!("{dc}:subject"), Field::Subject),
        (format!("{iptc}:Location"), Field::Location),
        (format!("{ps}:City"), Field::City),
    ];

    let mut elem: [Option<String>; FIELD_COUNT] = Default::default();
    let mut attr: [Option<String>; FIELD_COUNT] = Default::default();
    let mut keywords: Vec<String> = Vec::new();

    let mut field: Option<(Field, &str)> = None;
    let mut nest = 0u32;
    let mut in_li: Option<Option<String>> = None;
    let mut li_text = String::new();
    let mut direct = String::new();
    let mut items: Vec<(Option<String>, String)> = Vec::new();

    tokenize(xml, |tok| {
        match tok {
            Tok::Start { name, attrs, empty } => {
                for (key, value) in &attrs {
                    if let Some((_, f)) = specs.iter().find(|(tag, _)| tag == key)
                        && *f != Field::Subject
                        && attr[*f as usize].is_none()
                    {
                        attr[*f as usize] = clean_string(value);
                    }
                }
                match field {
                    None => {
                        if let Some((tag, which)) = specs.iter().find(|(tag, _)| name == tag)
                            && !empty
                        {
                            field = Some((*which, tag.as_str()));
                            nest = 1;
                            in_li = None;
                            li_text.clear();
                            direct.clear();
                            items.clear();
                        }
                    }
                    Some((_, tag)) => {
                        if name == tag {
                            if !empty {
                                nest += 1;
                            }
                        } else if is_li(name) {
                            let lang = attrs
                                .iter()
                                .find(|(k, _)| *k == "xml:lang")
                                .map(|(_, v)| v.clone());
                            if empty {
                                if items.len() < 4 * MAX_KEYWORDS {
                                    items.push((lang, String::new()));
                                }
                            } else {
                                in_li = Some(lang);
                                li_text.clear();
                            }
                        }
                    }
                }
            }
            Tok::Text(text) => {
                if field.is_some() {
                    if in_li.is_some() {
                        li_text.push_str(&text);
                    } else {
                        direct.push_str(&text);
                    }
                    // Borne la mémoire face à un texte énorme.
                    truncate_on_char_boundary(&mut li_text, 16 * MAX_STRING_CHARS);
                    truncate_on_char_boundary(&mut direct, 16 * MAX_STRING_CHARS);
                }
            }
            Tok::End(name) => {
                if let Some((which, tag)) = field {
                    if is_li(name) {
                        if let Some(lang) = in_li.take() {
                            // Borne le nombre d'éléments conservés.
                            if items.len() < 4 * MAX_KEYWORDS {
                                items.push((lang, std::mem::take(&mut li_text)));
                            }
                        }
                    } else if name == tag {
                        nest = nest.saturating_sub(1);
                        if nest == 0 {
                            let i = which as usize;
                            match which {
                                Field::Subject => {
                                    if keywords.is_empty() {
                                        keywords = normalize_keywords(
                                            items.iter().map(|(_, t)| t.clone()),
                                        );
                                    }
                                }
                                Field::Creator => {
                                    if elem[i].is_none() {
                                        elem[i] = join_creators(&items, &direct);
                                    }
                                }
                                _ => {
                                    if elem[i].is_none() {
                                        elem[i] = pick_title(&items, &direct);
                                    }
                                }
                            }
                            field = None;
                        }
                    }
                }
            }
        }
        true
    });

    let get = |f: Field| {
        elem[f as usize]
            .clone()
            .or_else(|| attr[f as usize].clone())
    };
    XmpFields {
        title: get(Field::Title),
        creator: get(Field::Creator),
        description: get(Field::Description),
        keywords,
        sublocation: get(Field::Location),
        city: get(Field::City),
    }
}

/// Tronque `s` à `max_bytes` octets au plus, sur une frontière de caractère (E6 : un
/// `String::truncate` au milieu d'un caractère multi-octets panique).
fn truncate_on_char_boundary(s: &mut String, max_bytes: usize) {
    if s.len() <= max_bytes {
        return;
    }
    let mut cut = max_bytes;
    while cut > 0 && !s.is_char_boundary(cut) {
        cut -= 1;
    }
    s.truncate(cut);
}

fn is_li(name: &str) -> bool {
    name == "rdf:li" || name.ends_with(":li")
}

fn pick_title(items: &[(Option<String>, String)], direct: &str) -> Option<String> {
    let default = items.iter().find(|(lang, text)| {
        lang.as_deref()
            .is_some_and(|l| l.eq_ignore_ascii_case("x-default"))
            && clean_string(text).is_some()
    });
    default
        .map(|(_, t)| t.as_str())
        .and_then(clean_string)
        .or_else(|| items.iter().find_map(|(_, t)| clean_string(t)))
        .or_else(|| clean_string(direct))
}

fn join_creators(items: &[(Option<String>, String)], direct: &str) -> Option<String> {
    let names: Vec<String> = items.iter().filter_map(|(_, t)| clean_string(t)).collect();
    if names.is_empty() {
        clean_string(direct)
    } else {
        clean_string(&names.join(", "))
    }
}

/// Préfixe lié à l'espace de noms `namespace` (`default` s'il n'est pas déclaré).
fn ns_prefix(xml: &str, namespace: &str, default: &str) -> String {
    if let Some(pos) = xml.find(namespace) {
        let before = &xml[..pos];
        if let Some(x) = before.rfind("xmlns:") {
            let name = &before[x + 6..];
            if let Some(eq) = name.find('=') {
                let candidate = &name[..eq];
                if !candidate.is_empty()
                    && candidate.len() <= 32
                    && candidate
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    return candidate.to_string();
                }
            }
        }
    }
    default.to_string()
}

enum Tok<'a> {
    Start {
        name: &'a str,
        attrs: Vec<(&'a str, String)>,
        empty: bool,
    },
    End(&'a str),
    Text(String),
}

/// Analyseur XML minimal : balises, attributs, texte, CDATA ; commentaires, instructions et
/// DOCTYPE sautés (aucune définition d'entité n'est interprétée). `sink` renvoie `false` pour
/// arrêter. Toutes les coupes de chaîne se font sur des délimiteurs ASCII.
fn tokenize<'a>(xml: &'a str, mut sink: impl FnMut(Tok<'a>) -> bool) {
    let b = xml.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    let mut events = 0usize;
    while i < n {
        events += 1;
        if events > 500_000 {
            return;
        }
        if b[i] != b'<' {
            let end = xml[i..].find('<').map_or(n, |p| i + p);
            let text = decode_entities(&xml[i..end]);
            if !sink(Tok::Text(text)) {
                return;
            }
            i = end;
            continue;
        }
        let rest = &xml[i..];
        if rest.starts_with("<!--") {
            match rest.find("-->") {
                Some(e) => i += e + 3,
                None => return,
            }
        } else if let Some(body) = rest.strip_prefix("<![CDATA[") {
            let (text, adv) = match body.find("]]>") {
                Some(e) => (&body[..e], 9 + e + 3),
                None => (body, rest.len()),
            };
            if !sink(Tok::Text(text.to_string())) {
                return;
            }
            i += adv;
        } else if rest.starts_with("<?") {
            match rest.find("?>") {
                Some(e) => i += e + 2,
                None => return,
            }
        } else if rest.starts_with("<!") {
            // DOCTYPE : saute, sous-ensemble interne `[...]` compris.
            let gt = rest.find('>');
            let lb = rest.find('[');
            let end = match (gt, lb) {
                (Some(g), Some(l)) if l < g => rest.find("]>").map(|e| e + 1),
                (Some(g), _) => Some(g),
                _ => None,
            };
            match end {
                Some(e) => i += e + 1,
                None => return,
            }
        } else if rest.starts_with("</") {
            let Some(gt) = rest.find('>') else { return };
            let name = rest[2..gt].trim();
            if !sink(Tok::End(name)) {
                return;
            }
            i += gt + 1;
        } else {
            match parse_start_tag(xml, i + 1) {
                Some((tok, next)) => {
                    let is_empty = matches!(tok, Tok::Start { empty: true, .. });
                    let end_name = match &tok {
                        Tok::Start { name, .. } => Some(*name),
                        _ => None,
                    };
                    if !sink(tok) {
                        return;
                    }
                    if is_empty
                        && let Some(name) = end_name
                        && !sink(Tok::End(name))
                    {
                        return;
                    }
                    i = next;
                }
                None => return,
            }
        }
    }
}

/// Analyse une balise ouvrante à partir de l'indice `start` (après `<`) ; renvoie le jeton et
/// l'indice suivant la balise.
fn parse_start_tag(xml: &str, start: usize) -> Option<(Tok<'_>, usize)> {
    let b = xml.as_bytes();
    let n = b.len();
    let is_ws = |c: u8| matches!(c, b' ' | b'\t' | b'\r' | b'\n');
    let mut i = start;
    while i < n && !is_ws(b[i]) && b[i] != b'/' && b[i] != b'>' {
        i += 1;
    }
    let name = &xml[start..i];
    let mut attrs: Vec<(&str, String)> = Vec::new();
    loop {
        while i < n && is_ws(b[i]) {
            i += 1;
        }
        if i >= n {
            return None;
        }
        match b[i] {
            b'>' => {
                return Some((
                    Tok::Start {
                        name,
                        attrs,
                        empty: false,
                    },
                    i + 1,
                ));
            }
            b'/' => {
                // `/>` attendu ; sinon `/` isolé ignoré.
                if i + 1 < n && b[i + 1] == b'>' {
                    return Some((
                        Tok::Start {
                            name,
                            attrs,
                            empty: true,
                        },
                        i + 2,
                    ));
                }
                i += 1;
            }
            _ => {
                let key_start = i;
                while i < n && !is_ws(b[i]) && b[i] != b'=' && b[i] != b'>' && b[i] != b'/' {
                    i += 1;
                }
                let key = &xml[key_start..i];
                while i < n && is_ws(b[i]) {
                    i += 1;
                }
                if i < n && b[i] == b'=' {
                    i += 1;
                    while i < n && is_ws(b[i]) {
                        i += 1;
                    }
                    if i >= n {
                        return None;
                    }
                    let value = if b[i] == b'"' || b[i] == b'\'' {
                        let quote = b[i];
                        let vs = i + 1;
                        let ve = b[vs..].iter().position(|&c| c == quote)? + vs;
                        i = ve + 1;
                        &xml[vs..ve]
                    } else {
                        let vs = i;
                        while i < n && !is_ws(b[i]) && b[i] != b'>' {
                            i += 1;
                        }
                        &xml[vs..i]
                    };
                    if attrs.len() < 64 {
                        attrs.push((key, decode_entities(value)));
                    }
                } else if attrs.len() < 64 {
                    attrs.push((key, String::new()));
                }
            }
        }
    }
}

/// Décode les cinq entités prédéfinies et les références numériques ; le reste est conservé tel
/// quel.
fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let decoded = after.find(';').filter(|&semi| semi <= 10).and_then(|semi| {
            let entity = &after[..semi];
            let ch = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => entity.strip_prefix('#').and_then(|num| {
                    let code = match num.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => num.parse::<u32>().ok(),
                    };
                    code.and_then(char::from_u32)
                }),
            };
            ch.map(|c| (c, semi))
        });
        match decoded {
            Some((c, semi)) => {
                out.push(c);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------------------------
// IPTC IIM

/// Extrait les champs d'un segment APP13 Photoshop (ressource 8BIM `0x0404`).
fn parse_photoshop_iptc(payload: &[u8]) -> Option<IimFields> {
    let data = payload.strip_prefix(PHOTOSHOP_HEADER)?;
    let mut i = 0usize;
    while i + 12 <= data.len() {
        if &data[i..i + 4] != b"8BIM" {
            return None;
        }
        let id = u16::from_be_bytes([data[i + 4], data[i + 5]]);
        let name_len = data[i + 6] as usize;
        // Octet de longueur + nom, complétés à une longueur paire.
        let name_total = (1 + name_len + 1) & !1;
        let size_at = i + 6 + name_total;
        let size_bytes = data.get(size_at..size_at + 4)?;
        let size = u32::from_be_bytes(size_bytes.try_into().ok()?) as usize;
        let body_at = size_at + 4;
        let body_end = body_at.checked_add(size)?;
        let body = data.get(body_at..body_end)?;
        if id == 0x0404 {
            return Some(parse_iim_fields(body));
        }
        i = body_end + (size & 1);
    }
    None
}

/// Lit les ensembles IIM : 2:05 « Object Name » (titre), 2:80 « By-line » (répétable), 1:90
/// (jeu de caractères, UTF-8 si `ESC % G`). À défaut du marqueur, Latin-1.
pub fn parse_iim(data: &[u8]) -> (Option<String>, Option<String>) {
    let f = parse_iim_fields(data);
    (f.title, f.creator)
}

/// Comme [`parse_iim`], avec en plus 2:120 (légende), 2:25 (mots-clés, répétable), 2:92
/// (sous-lieu) et 2:90 (ville).
pub fn parse_iim_fields(data: &[u8]) -> IimFields {
    let mut utf8 = false;
    let mut title_raw: Option<&[u8]> = None;
    let mut caption_raw: Option<&[u8]> = None;
    let mut sub_raw: Option<&[u8]> = None;
    let mut city_raw: Option<&[u8]> = None;
    let mut bylines: Vec<&[u8]> = Vec::new();
    let mut keywords_raw: Vec<&[u8]> = Vec::new();
    let mut i = 0usize;
    while i + 5 <= data.len() {
        if data[i] != 0x1C {
            break;
        }
        let record = data[i + 1];
        let dataset = data[i + 2];
        let len = u16::from_be_bytes([data[i + 3], data[i + 4]]);
        if len & 0x8000 != 0 {
            // Longueur étendue : non prise en charge pour ces champs.
            break;
        }
        let len = len as usize;
        let Some(value) = data.get(i + 5..i + 5 + len) else {
            break;
        };
        match (record, dataset) {
            (1, 90) => utf8 = value == [0x1B, 0x25, 0x47],
            (2, 5) if title_raw.is_none() => title_raw = Some(value),
            (2, 80) if bylines.len() < 32 => bylines.push(value),
            (2, 120) if caption_raw.is_none() => caption_raw = Some(value),
            (2, 25) if keywords_raw.len() < 4 * MAX_KEYWORDS => keywords_raw.push(value),
            (2, 92) if sub_raw.is_none() => sub_raw = Some(value),
            (2, 90) if city_raw.is_none() => city_raw = Some(value),
            _ => {}
        }
        i += 5 + len;
    }
    let decode = |bytes: &[u8]| -> String {
        if utf8 {
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            bytes.iter().map(|&b| b as char).collect()
        }
    };
    let one = |raw: Option<&[u8]>| raw.map(decode).and_then(|t| clean_string(&t));
    let names: Vec<String> = bylines
        .into_iter()
        .filter_map(|b| clean_string(&decode(b)))
        .collect();
    let creator = if names.is_empty() {
        None
    } else {
        clean_string(&names.join(", "))
    };
    IimFields {
        title: one(title_raw),
        creator,
        description: one(caption_raw),
        keywords: normalize_keywords(keywords_raw.into_iter().map(decode)),
        sublocation: one(sub_raw),
        city: one(city_raw),
    }
}

// ---------------------------------------------------------------------------------------------
// ICC

fn be32(data: &[u8], at: usize) -> Option<usize> {
    let bytes: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes) as usize)
}

/// Description (`desc`) d'un profil ICC (v2 `desc` ou v4 `mluc`).
pub fn icc_description(profile: &[u8]) -> Option<String> {
    let count = be32(profile, 128)?.min(200);
    for t in 0..count {
        let entry = 132 + t * 12;
        if profile.get(entry..entry + 4)? != b"desc" {
            continue;
        }
        let offset = be32(profile, entry + 4)?;
        let size = be32(profile, entry + 8)?;
        let tag = profile.get(offset..offset.checked_add(size)?)?;
        return match tag.get(..4)? {
            b"desc" => {
                let n = be32(tag, 8)?;
                let text = tag.get(12..12usize.checked_add(n)?)?;
                let text = text.split(|&c| c == 0).next().unwrap_or(&[]);
                clean_string(&String::from_utf8_lossy(text))
            }
            b"mluc" => {
                let records = be32(tag, 8)?;
                if records == 0 {
                    return None;
                }
                let len = be32(tag, 20)?;
                let off = be32(tag, 24)?;
                let raw = tag.get(off..off.checked_add(len)?)?;
                let units: Vec<u16> = raw
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
                clean_string(&String::from_utf16_lossy(&units))
            }
            _ => None,
        };
    }
    None
}

fn contains_srgb(profile: &[u8]) -> bool {
    let ascii = b"sRGB";
    let utf16: [u8; 8] = [0, b's', 0, b'R', 0, b'G', 0, b'B'];
    profile.windows(4).any(|w| w == ascii) || profile.windows(8).any(|w| w == utf16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn xmp_element_form_prefers_x_default() {
        let xml = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
        <rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/">
        <dc:title><rdf:Alt><rdf:li xml:lang="en-US">Lake mist</rdf:li><rdf:li xml:lang="x-default">Brume sur le lac</rdf:li></rdf:Alt></dc:title>
        <dc:creator><rdf:Seq><rdf:li>Hélène Tremblay</rdf:li></rdf:Seq></dc:creator>
        </rdf:Description></rdf:RDF></x:xmpmeta>"#;
        let (title, creator) = parse_xmp(xml);
        assert_eq!(title.as_deref(), Some("Brume sur le lac"));
        assert_eq!(creator.as_deref(), Some("Hélène Tremblay"));
    }

    #[test]
    fn xmp_first_item_when_no_default_and_multiple_creators_joined() {
        let xml = r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/">
        <dc:title><rdf:Alt><rdf:li xml:lang="fr-CA">Premier</rdf:li><rdf:li xml:lang="en">Second</rdf:li></rdf:Alt></dc:title>
        <dc:creator><rdf:Seq><rdf:li>A B</rdf:li><rdf:li>C D</rdf:li></rdf:Seq></dc:creator></rdf:Description>"#;
        let (title, creator) = parse_xmp(xml);
        assert_eq!(title.as_deref(), Some("Premier"));
        assert_eq!(creator.as_deref(), Some("A B, C D"));
    }

    #[test]
    fn xmp_attribute_form_entities_and_char_refs() {
        let xml = r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:title='Chiens &amp; chats &#233; &#x1F341; &lt;3' dc:creator="Jean &quot;J&quot; Roy"/>"#;
        let (title, creator) = parse_xmp(xml);
        assert_eq!(title.as_deref(), Some("Chiens & chats é 🍁 <3"));
        assert_eq!(creator.as_deref(), Some("Jean \"J\" Roy"));
    }

    #[test]
    fn xmp_custom_prefix_cdata_and_empty() {
        let xml = r#"<rdf:Description xmlns:d="http://purl.org/dc/elements/1.1/">
        <d:title><rdf:Alt><rdf:li xml:lang="x-default"><![CDATA[A <b> C]]></rdf:li></rdf:Alt></d:title>
        <d:creator><rdf:Seq><rdf:li>   </rdf:li></rdf:Seq></d:creator></rdf:Description>"#;
        let (title, creator) = parse_xmp(xml);
        assert_eq!(title.as_deref(), Some("A <b> C"));
        assert_eq!(creator, None);
    }

    #[test]
    fn xmp_doctype_entities_are_not_expanded() {
        let xml = r#"<!DOCTYPE x [<!ENTITY lol "lol">]><r xmlns:dc="http://purl.org/dc/elements/1.1/" dc:title="&lol;x"/>"#;
        let (title, _) = parse_xmp(xml);
        assert_eq!(title.as_deref(), Some("&lol;x"));
    }

    #[test]
    fn strings_are_trimmed_truncated_and_controls_removed() {
        assert_eq!(clean_string("  \t "), None);
        assert_eq!(clean_string("a\nb\0c").as_deref(), Some("a b c"));
        let long = "é".repeat(5_000);
        assert_eq!(
            clean_string(&long).unwrap().chars().count(),
            MAX_STRING_CHARS
        );
        // NFD → NFC
        assert_eq!(clean_string("e\u{301}").as_deref(), Some("é"));
    }

    #[test]
    fn oversized_xmp_is_ignored() {
        let mut xml =
            String::from(r#"<r xmlns:dc="http://purl.org/dc/elements/1.1/" dc:title="x"/>"#);
        xml.push_str(&" ".repeat(MAX_XMP_BYTES));
        assert_eq!(parse_xmp(&xml), (None, None));
    }

    fn iim(items: &[(u8, u8, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (r, d, v) in items {
            out.extend_from_slice(&[0x1C, *r, *d]);
            out.extend_from_slice(&(v.len() as u16).to_be_bytes());
            out.extend_from_slice(v);
        }
        out
    }

    #[test]
    fn iim_latin1_and_utf8() {
        let latin = iim(&[
            (2, 5, b"\xC9t\xE9"),
            (2, 80, b"H\xE9l\xE8ne"),
            (2, 80, b"Jean"),
        ]);
        let (t, c) = parse_iim(&latin);
        assert_eq!(t.as_deref(), Some("Été"));
        assert_eq!(c.as_deref(), Some("Hélène, Jean"));
        let utf = iim(&[(1, 90, &[0x1B, 0x25, 0x47]), (2, 5, "Été 🍁".as_bytes())]);
        assert_eq!(parse_iim(&utf).0.as_deref(), Some("Été 🍁"));
    }

    #[test]
    fn iim_truncated_does_not_panic() {
        let data = iim(&[(2, 5, b"abcdef")]);
        for cut in 0..data.len() {
            let _ = parse_iim(&data[..cut]);
        }
    }

    #[test]
    fn long_multibyte_xmp_title_does_not_panic() {
        // E6 : 16 000 octets tombaient au milieu d'un « é » (2 octets) et paniquaient.
        let long = "é".repeat(9000);
        let xml = format!(
            r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">a{long}</rdf:li></rdf:Alt></dc:title></rdf:Description>"#
        );
        let (title, _) = parse_xmp(&xml);
        assert!(title.is_some());
        let direct = format!(
            r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>a{long}</dc:title></rdf:Description>"#
        );
        assert!(parse_xmp(&direct).0.is_some());
    }

    const RDF_HEAD: &str = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">"#;

    #[test]
    fn xmp_description_keywords_and_location_element_form() {
        let xml = format!(
            r#"{RDF_HEAD}<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:photoshop="http://ns.adobe.com/photoshop/1.0/" xmlns:Iptc4xmpCore="http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/">
            <dc:description><rdf:Alt><rdf:li xml:lang="en">Mist</rdf:li><rdf:li xml:lang="x-default">Brume sur le lac.</rdf:li></rdf:Alt></dc:description>
            <dc:subject><rdf:Bag><rdf:li>lac</rdf:li><rdf:li>Brume</rdf:li><rdf:li>LAC</rdf:li><rdf:li>  </rdf:li></rdf:Bag></dc:subject>
            <Iptc4xmpCore:Location>Quai</Iptc4xmpCore:Location>
            <photoshop:City>Alma</photoshop:City>
            </rdf:Description></rdf:RDF>"#
        );
        let f = parse_xmp_fields(&xml);
        assert_eq!(f.description.as_deref(), Some("Brume sur le lac."));
        assert_eq!(f.keywords, vec!["lac", "Brume"]);
        assert_eq!(f.sublocation.as_deref(), Some("Quai"));
        assert_eq!(f.city.as_deref(), Some("Alma"));
        assert_eq!(
            compose_location(f.sublocation.as_deref(), f.city.as_deref()).as_deref(),
            Some("Quai, Alma")
        );
    }

    #[test]
    fn xmp_location_attribute_form_and_custom_prefixes() {
        let xml = r#"<rdf:Description xmlns:p="http://ns.adobe.com/photoshop/1.0/" xmlns:ic="http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/" xmlns:d="http://purl.org/dc/elements/1.1/" ic:Location="Jetée" p:City="Saguenay" d:description="Légende"/>"#;
        let f = parse_xmp_fields(xml);
        assert_eq!(f.sublocation.as_deref(), Some("Jetée"));
        assert_eq!(f.city.as_deref(), Some("Saguenay"));
        assert_eq!(f.description.as_deref(), Some("Légende"));
        // Un préfixe par défaut ne correspond pas quand un autre est déclaré.
        let other = r#"<r xmlns:p="http://ns.adobe.com/photoshop/1.0/"><photoshop:City>X</photoshop:City></r>"#;
        assert_eq!(parse_xmp_fields(other).city, None);
    }

    #[test]
    fn location_composition_without_duplicate() {
        assert_eq!(
            compose_location(Some("Alma"), Some("alma")).as_deref(),
            Some("Alma")
        );
        assert_eq!(
            compose_location(None, Some("Alma")).as_deref(),
            Some("Alma")
        );
        assert_eq!(
            compose_location(Some("Quai"), None).as_deref(),
            Some("Quai")
        );
        assert_eq!(compose_location(None, None), None);
    }

    #[test]
    fn keywords_are_bounded_and_deduplicated() {
        let items: String = (0..500)
            .map(|i| format!("<rdf:li>mot{}</rdf:li>", i % 200))
            .collect();
        let xml = format!(
            r#"<r xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:subject><rdf:Bag>{items}</rdf:Bag></dc:subject></r>"#
        );
        let k = parse_xmp_fields(&xml).keywords;
        assert_eq!(k.len(), MAX_KEYWORDS);
        assert_eq!(k[0], "mot0");
    }

    #[test]
    fn iim_caption_keywords_and_location() {
        let data = iim(&[
            (2, 120, b"L\xE9gende"),
            (2, 25, b"lac"),
            (2, 25, b"Lac"),
            (2, 25, b"brume"),
            (2, 92, b"Quai"),
            (2, 90, b"Alma"),
        ]);
        let f = parse_iim_fields(&data);
        assert_eq!(f.description.as_deref(), Some("Légende"));
        assert_eq!(f.keywords, vec!["lac", "brume"]);
        assert_eq!(f.sublocation.as_deref(), Some("Quai"));
        assert_eq!(f.city.as_deref(), Some("Alma"));
    }

    #[test]
    fn xmp_wins_over_iptc_and_iptc_is_fallback() {
        let found = Found {
            xmp: Some(XmpFields {
                keywords: vec!["xmp".into()],
                ..Default::default()
            }),
            iptc: Some(IimFields {
                keywords: vec!["iptc".into()],
                description: Some("Légende IPTC".into()),
                city: Some("Alma".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let m = found.finish();
        assert_eq!(m.keywords, vec!["xmp"]);
        assert_eq!(m.description.as_deref(), Some("Légende IPTC"));
        assert_eq!(m.location.as_deref(), Some("Alma"));
    }

    #[test]
    fn hostile_nested_and_unclosed_fields_do_not_panic() {
        let xml = r#"<r xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:subject><dc:subject><rdf:li>a<dc:description><rdf:li>"#;
        let f = parse_xmp_fields(xml);
        assert!(f.keywords.len() <= MAX_KEYWORDS);
        let _ = parse_iim_fields(&[0x1C, 2, 25, 0xFF, 0xFF, 1, 2]);
    }

    proptest! {
        #[test]
        fn random_text_never_panics_new_fields(s in "\\PC{0,512}") {
            let wrapped = format!("<a xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\"><dc:subject><rdf:li>{s}<dc:description>{s}<photoshop:City>{s}");
            let f = parse_xmp_fields(&wrapped);
            prop_assert!(f.keywords.len() <= MAX_KEYWORDS);
        }
    }

    proptest! {
        #[test]
        fn truncate_on_char_boundary_is_valid_for_any_text(s in "\\PC{0,300}", max in 0usize..400) {
            let mut t = s.clone();
            truncate_on_char_boundary(&mut t, max);
            prop_assert!(t.len() <= max || t == s);
            prop_assert!(s.starts_with(&t));
        }

        #[test]
        fn long_multibyte_xmp_never_panics(
            unit in prop::sample::select(vec!["é", "€", "😀", "日", "aé"]),
            count in 3000usize..9000,
        ) {
            let long = unit.repeat(count);
            let xml = format!(
                "<rdf:Description xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{long}</rdf:li></rdf:Alt></dc:title><dc:creator><rdf:Seq><rdf:li>{long}</rdf:li></rdf:Seq></dc:creator></rdf:Description>"
            );
            let _ = parse_xmp(&xml);
            let direct = format!("<a xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{long}</dc:title>");
            let _ = parse_xmp(&direct);
        }

        #[test]
        fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..4096)) {
            let _ = read_bytes(&bytes);
            let mut with_soi = vec![0xFF, 0xD8];
            with_soi.extend_from_slice(&bytes);
            let _ = read_bytes(&with_soi);
            let _ = parse_iim(&bytes);
            let _ = icc_description(&bytes);
            let _ = parse_xmp_bytes(&bytes);
        }

        #[test]
        fn random_segments_never_panic(
            marker in prop::sample::select(vec![0xE1u8, 0xE2, 0xED]),
            body in proptest::collection::vec(any::<u8>(), 0..2048),
            header in prop::sample::select(vec![
                XMP_HEADER.to_vec(), ICC_HEADER.to_vec(), PHOTOSHOP_HEADER.to_vec(), Vec::new()
            ]),
        ) {
            let mut payload = header;
            payload.extend_from_slice(&body);
            let mut jpeg = vec![0xFF, 0xD8, 0xFF, marker];
            jpeg.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
            jpeg.extend_from_slice(&payload);
            let _ = read_bytes(&jpeg);
        }

        #[test]
        fn random_text_never_panics_xmp(s in "\\PC{0,512}") {
            let _ = parse_xmp(&s);
            let wrapped = format!("<a xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{s}<dc:creator><rdf:li>{s}");
            let _ = parse_xmp(&wrapped);
        }

        #[test]
        fn truncated_valid_xmp_never_panics(cut in 0usize..400) {
            let xml = r#"<rdf:Description xmlns:dc="http://purl.org/dc/elements/1.1/" dc:title="é &amp; x"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Été</rdf:li></rdf:Alt></dc:title></rdf:Description>"#;
            let mut cut = cut.min(xml.len());
            while !xml.is_char_boundary(cut) { cut -= 1; }
            let _ = parse_xmp(&xml[..cut]);
        }
    }
}
