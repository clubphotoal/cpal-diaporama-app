//! Générateur de dossiers « export Lightroom » synthétiques (créés au moment du test, aucun
//! binaire versionné) : JPEG `0001.jpg`… avec XMP (`dc:title`, `dc:creator`), un cas IPTC seul,
//! un fichier hors séquence et un fichier non JPEG. Autonome : peut être inclus par d'autres
//! crates avec `#[path]`.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use image::{Rgb, RgbImage};

pub const AUTHOR: &str = "Hélène Tremblay";
pub const TITLE_1: &str = "Brume sur le lac";
pub const TITLE_2: &str = "Été à l'île d'Orléans 🍁";
pub const TITLE_4_IPTC: &str = "Titre IPTC accentué é";
pub const TITLE_5: &str = "Chiens & chats <3";
pub const MULTI_AUTHORS: &str = "Hélène Tremblay, Jean Roy";

/// Ce que contient le dossier généré par [`build_lightroom_export`].
pub struct Export {
    pub folder: PathBuf,
}

pub fn jpeg(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let mut img = RgbImage::from_pixel(width, height, Rgb(color));
    // Un repère pour que chaque image soit différente et non uniforme.
    for y in 0..height / 4 {
        for x in 0..width / 4 {
            img.put_pixel(x, y, Rgb([255 - color[0], 255 - color[1], 255 - color[2]]));
        }
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&img)
        .expect("encodage JPEG");
    out
}

/// Insère des segments juste après le SOI.
pub fn with_segments(jpeg: &[u8], segments: &[Vec<u8>]) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    for s in segments {
        out.extend_from_slice(s);
    }
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, marker];
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Segment APP1 XMP comme Lightroom l'écrit (forme élément, `rdf:Alt` / `rdf:Seq`).
pub fn xmp_app1(title: Option<&str>, creators: &[&str]) -> Vec<u8> {
    xmp_app1_rich(title, creators, None, &[], None, None)
}

/// Comme [`xmp_app1`], avec légende (`dc:description`), mots-clés (`dc:subject`, `rdf:Bag`),
/// sous-lieu (`Iptc4xmpCore:Location`) et ville (`photoshop:City`).
pub fn xmp_app1_rich(
    title: Option<&str>,
    creators: &[&str],
    description: Option<&str>,
    keywords: &[&str],
    sublocation: Option<&str>,
    city: Option<&str>,
) -> Vec<u8> {
    let mut xml = String::from(
        "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
         <x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
         <rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" xmlns:photoshop=\"http://ns.adobe.com/photoshop/1.0/\" xmlns:Iptc4xmpCore=\"http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/\" xmp:Rating=\"3\">\n",
    );
    if let Some(title) = title {
        xml.push_str(&format!(
            "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:title>\n",
            xml_escape(title)
        ));
    }
    if !creators.is_empty() {
        xml.push_str("<dc:creator><rdf:Seq>");
        for c in creators {
            xml.push_str(&format!("<rdf:li>{}</rdf:li>", xml_escape(c)));
        }
        xml.push_str("</rdf:Seq></dc:creator>\n");
    }
    if let Some(d) = description {
        xml.push_str(&format!(
            "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>\n",
            xml_escape(d)
        ));
    }
    if !keywords.is_empty() {
        xml.push_str("<dc:subject><rdf:Bag>");
        for k in keywords {
            xml.push_str(&format!("<rdf:li>{}</rdf:li>", xml_escape(k)));
        }
        xml.push_str("</rdf:Bag></dc:subject>\n");
    }
    if let Some(l) = sublocation {
        xml.push_str(&format!(
            "<Iptc4xmpCore:Location>{}</Iptc4xmpCore:Location>\n",
            xml_escape(l)
        ));
    }
    if let Some(c) = city {
        xml.push_str(&format!(
            "<photoshop:City>{}</photoshop:City>\n",
            xml_escape(c)
        ));
    }
    xml.push_str("</rdf:Description></rdf:RDF></x:xmpmeta>\n<?xpacket end=\"w\"?>");
    let mut payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    payload.extend_from_slice(xml.as_bytes());
    segment(0xE1, &payload)
}

/// Segment APP13 Photoshop avec IPTC IIM : 2:05 titre, 2:80 auteur ; UTF-8 si `utf8`, sinon
/// Latin-1.
pub fn iptc_app13(title: Option<&str>, byline: Option<&str>, utf8: bool) -> Vec<u8> {
    let encode = |s: &str| -> Vec<u8> {
        if utf8 {
            s.as_bytes().to_vec()
        } else {
            s.chars().map(|c| c as u32 as u8).collect()
        }
    };
    let mut iim = Vec::new();
    let mut put = |record: u8, dataset: u8, value: &[u8]| {
        iim.extend_from_slice(&[0x1C, record, dataset]);
        iim.extend_from_slice(&(value.len() as u16).to_be_bytes());
        iim.extend_from_slice(value);
    };
    if utf8 {
        put(1, 90, &[0x1B, 0x25, 0x47]);
    }
    if let Some(t) = title {
        put(2, 5, &encode(t));
    }
    if let Some(b) = byline {
        put(2, 80, &encode(b));
    }
    let mut payload = b"Photoshop 3.0\0".to_vec();
    payload.extend_from_slice(b"8BIM");
    payload.extend_from_slice(&0x0404u16.to_be_bytes());
    payload.extend_from_slice(&[0, 0]); // nom Pascal vide + remplissage
    payload.extend_from_slice(&(iim.len() as u32).to_be_bytes());
    payload.extend_from_slice(&iim);
    if iim.len() % 2 == 1 {
        payload.push(0);
    }
    segment(0xED, &payload)
}

/// Segment APP2 avec un profil ICC minimal (version 2, étiquette `desc`) décrit par `desc`.
pub fn icc_app2(desc: &str) -> Vec<u8> {
    let mut tag = b"desc".to_vec();
    tag.extend_from_slice(&[0; 4]);
    tag.extend_from_slice(&((desc.len() + 1) as u32).to_be_bytes());
    tag.extend_from_slice(desc.as_bytes());
    tag.push(0);
    let mut profile = vec![0u8; 128];
    profile.extend_from_slice(&1u32.to_be_bytes());
    profile.extend_from_slice(b"desc");
    profile.extend_from_slice(&144u32.to_be_bytes());
    profile.extend_from_slice(&(tag.len() as u32).to_be_bytes());
    profile.extend_from_slice(&tag);
    let size = profile.len() as u32;
    profile[..4].copy_from_slice(&size.to_be_bytes());
    let mut payload = b"ICC_PROFILE\0".to_vec();
    payload.extend_from_slice(&[1, 1]);
    payload.extend_from_slice(&profile);
    segment(0xE2, &payload)
}

pub fn write(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("écriture du fichier de test");
}

/// Dossier d'export synthétique dans `root` :
///
/// - `0001.jpg` titre + auteur ; `0002.jpg` titre accentué + émoji ; `0003.jpg` sans titre ;
/// - `0004.jpg` IPTC seulement (Latin-1) ; `0005.jpg` entité `&amp;`, deux auteurs ;
/// - `IMG_1234.jpg` hors séquence, sans métadonnées ; `notes.txt` non JPEG.
///
/// Auteurs : « Hélène Tremblay » sur 0001 à 0004, deux auteurs sur 0005 (donc majorité).
pub fn build_lightroom_export(root: &Path) -> Export {
    std::fs::create_dir_all(root).expect("création du dossier");
    let size = (320, 240);
    let colors = [
        [200, 60, 60],
        [60, 160, 80],
        [70, 90, 200],
        [210, 180, 60],
        [150, 70, 170],
        [90, 90, 90],
    ];
    let img = |i: usize| jpeg(size.0, size.1, colors[i]);
    write(
        &root.join("0001.jpg"),
        &with_segments(&img(0), &[xmp_app1(Some(TITLE_1), &[AUTHOR])]),
    );
    write(
        &root.join("0002.jpg"),
        &with_segments(&img(1), &[xmp_app1(Some(TITLE_2), &[AUTHOR])]),
    );
    write(
        &root.join("0003.jpg"),
        &with_segments(&img(2), &[xmp_app1(None, &[AUTHOR])]),
    );
    write(
        &root.join("0004.jpg"),
        &with_segments(
            &img(3),
            &[iptc_app13(Some(TITLE_4_IPTC), Some(AUTHOR), false)],
        ),
    );
    write(
        &root.join("0005.jpg"),
        &with_segments(&img(4), &[xmp_app1(Some(TITLE_5), &[AUTHOR, "Jean Roy"])]),
    );
    write(&root.join("IMG_1234.jpg"), &img(5));
    write(&root.join("notes.txt"), b"pas une image");
    Export {
        folder: root.to_path_buf(),
    }
}

/// WAV mono 16 bits : sinusoïde de `seconds` secondes (audible dès le premier échantillon
/// utile).
pub fn write_sine_wav(path: &Path, seconds: u32, sample_rate: u32) {
    let n = (seconds * sample_rate) as usize;
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        let t = i as f64 / sample_rate as f64;
        let v = (t * 440.0 * std::f64::consts::TAU).sin() * 0.4;
        data.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    write(path, &out);
}
