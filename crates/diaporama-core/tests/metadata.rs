//! Tests d'intégration de `metadata.rs` (E12) sur des JPEG synthétiques.

mod common;

use common::lightroom_export::*;
use diaporama_core::metadata::{self, MAX_STRING_CHARS};
use tempfile::tempdir;

fn base() -> Vec<u8> {
    jpeg(64, 48, [120, 130, 140])
}

#[test]
fn export_files_are_read_back() {
    let dir = tempdir().unwrap();
    build_lightroom_export(dir.path());
    let read = |n: &str| metadata::read_file(&dir.path().join(n)).unwrap();

    let m = read("0001.jpg");
    assert_eq!(m.title.as_deref(), Some(TITLE_1));
    assert_eq!(m.creator.as_deref(), Some(AUTHOR));
    assert!(!m.non_srgb && m.icc_description.is_none());

    assert_eq!(read("0002.jpg").title.as_deref(), Some(TITLE_2));
    let m3 = read("0003.jpg");
    assert_eq!((m3.title, m3.creator.as_deref()), (None, Some(AUTHOR)));
    // IPTC seul, Latin-1.
    let m4 = read("0004.jpg");
    assert_eq!(m4.title.as_deref(), Some(TITLE_4_IPTC));
    assert_eq!(m4.creator.as_deref(), Some(AUTHOR));
    // Entité et plusieurs auteurs.
    let m5 = read("0005.jpg");
    assert_eq!(m5.title.as_deref(), Some(TITLE_5));
    assert_eq!(m5.creator.as_deref(), Some(MULTI_AUTHORS));
    assert_eq!(read("IMG_1234.jpg"), Default::default());
}

#[test]
fn xmp_wins_over_iptc_and_iptc_fills_gaps() {
    let both = with_segments(
        &base(),
        &[
            xmp_app1(Some("XMP"), &[]),
            iptc_app13(Some("IPTC"), Some("Auteur IPTC"), true),
        ],
    );
    let m = metadata::read_bytes(&both);
    assert_eq!(m.title.as_deref(), Some("XMP"));
    assert_eq!(m.creator.as_deref(), Some("Auteur IPTC"));
}

#[test]
fn iptc_utf8_marker_is_honoured() {
    let utf8 = with_segments(&base(), &[iptc_app13(Some("Été 🍁"), Some("Zoé"), true)]);
    let m = metadata::read_bytes(&utf8);
    assert_eq!(
        (m.title.as_deref(), m.creator.as_deref()),
        (Some("Été 🍁"), Some("Zoé"))
    );
    let latin = with_segments(&base(), &[iptc_app13(Some("Été"), Some("Zoé"), false)]);
    let m = metadata::read_bytes(&latin);
    assert_eq!(
        (m.title.as_deref(), m.creator.as_deref()),
        (Some("Été"), Some("Zoé"))
    );
}

#[test]
fn empty_and_whitespace_values_are_none() {
    let jpg = with_segments(&base(), &[xmp_app1(Some("   "), &["  "])]);
    let m = metadata::read_bytes(&jpg);
    assert_eq!((m.title, m.creator), (None, None));
}

#[test]
fn long_strings_are_truncated() {
    let long = "é".repeat(MAX_STRING_CHARS * 3);
    let jpg = with_segments(&base(), &[xmp_app1(Some(&long), &[])]);
    let title = metadata::read_bytes(&jpg).title.unwrap();
    assert_eq!(title.chars().count(), MAX_STRING_CHARS);
}

#[test]
fn icc_profiles() {
    let srgb = with_segments(&base(), &[icc_app2("sRGB IEC61966-2.1")]);
    let m = metadata::read_bytes(&srgb);
    assert!(!m.non_srgb);
    assert_eq!(m.icc_description.as_deref(), Some("sRGB IEC61966-2.1"));

    let p3 = with_segments(&base(), &[icc_app2("Display P3")]);
    let m = metadata::read_bytes(&p3);
    assert!(m.non_srgb);
    assert_eq!(m.icc_description.as_deref(), Some("Display P3"));

    let none = metadata::read_bytes(&base());
    assert!(!none.non_srgb, "pas de profil : sRGB supposé");
}

#[test]
fn hostile_inputs_do_not_panic() {
    // Aucune donnée, SOI seul, segment tronqué, longueur invalide, boucle de remplissage.
    for bytes in [
        vec![],
        vec![0xFF, 0xD8],
        vec![0xFF, 0xD8, 0xFF, 0xE1],
        vec![0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF, 1, 2, 3],
        vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x00],
        vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x01],
        vec![0xFF, 0xD8, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF],
        b"pas un JPEG du tout".to_vec(),
    ] {
        let _ = metadata::read_bytes(&bytes);
    }
    // Chaque troncature d'un vrai fichier.
    let full = with_segments(
        &base(),
        &[
            xmp_app1(Some("T"), &["A"]),
            iptc_app13(Some("t"), Some("a"), true),
            icc_app2("x"),
        ],
    );
    for cut in 0..full.len().min(3000) {
        let _ = metadata::read_bytes(&full[..cut]);
    }
    // Un XMP géant (segment maximal) rempli de balises ouvertes.
    let mut payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    payload.extend(std::iter::repeat_n(b'<', 65_000));
    let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE1];
    jpg.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    jpg.extend_from_slice(&payload);
    let _ = metadata::read_bytes(&jpg);
    // Entités et imbrication profonde.
    let nested = format!(
        "<a xmlns:dc=\"http://purl.org/dc/elements/1.1/\">{}",
        "<dc:title>".repeat(50_000)
    );
    let _ = metadata::parse_xmp(&nested);
}

#[test]
fn only_the_header_is_read() {
    // Un lecteur qui échoue après l'en-tête prouve qu'on ne lit pas l'image.
    struct Limited<'a> {
        data: &'a [u8],
        pos: usize,
        limit: usize,
    }
    impl std::io::Read for Limited<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.pos >= self.limit {
                panic!("lecture au-delà de l'en-tête");
            }
            let n = buf
                .len()
                .min(self.limit - self.pos)
                .min(self.data.len() - self.pos);
            buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }
    let jpg = with_segments(&base(), &[xmp_app1(Some("T"), &[])]);
    let sos = jpg.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    // Le lecteur s'arrête juste après le marqueur SOS.
    let reader = Limited {
        data: &jpg,
        pos: 0,
        limit: sos + 2,
    };
    let m = metadata::read_from(std::io::BufReader::with_capacity(16, reader));
    assert_eq!(m.title.as_deref(), Some("T"));
}
