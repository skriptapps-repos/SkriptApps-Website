// Génère, à la compilation, la liste des images de public/screenshots (équivalent de src/lib/screenshots.js).
// Aucun fs::read_dir au runtime : le résultat est figé dans le binaire.
//update: fixed service_role in cloudflare
use std::{env, fs, path::Path};

const EXT: [&str; 6] = ["png", "jpg", "jpeg", "webp", "avif", "gif"];

fn is_img(name: &str) -> bool {
    let l = name.to_lowercase();
    EXT.iter().any(|e| l.ends_with(&format!(".{e}")))
}

fn list(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = match fs::read_dir(dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| is_img(n))
            .collect(),
        Err(_) => vec![],
    };
    v.sort_by(|a, b| natural_cmp(a, b));
    v
}

// Tri « numérique » : blocs de chiffres comparés comme des nombres, le reste sans tenir compte de la casse
fn chunks(s: &str) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = vec![];
    for c in s.chars() {
        let d = c.is_ascii_digit();
        match out.last_mut() {
            Some((k, t)) if *k == d => t.push(c),
            _ => out.push((d, c.to_string())),
        }
    }
    out
}
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (ca, cb) = (chunks(a), chunks(b));
    for (x, y) in ca.iter().zip(cb.iter()) {
        let o = if x.0 && y.0 {
            let (nx, ny) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
            nx.len().cmp(&ny.len()).then(nx.cmp(ny))
        } else {
            x.1.to_lowercase().cmp(&y.1.to_lowercase())
        };
        if o != std::cmp::Ordering::Equal {
            return o;
        }
    }
    ca.len().cmp(&cb.len())
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn main() {
    println!("cargo:rerun-if-changed=public/screenshots");
    println!("cargo:rerun-if-changed=data/changelog.json");
    let root = Path::new("public").join("screenshots");
    let mut code = String::from("pub static SHOTS: &[(&str, &[&str])] = &[\n");
    // clé "" = images posées directement dans public/screenshots/ ; sinon chemin relatif du dossier, à tous les niveaux
    // (ex. « skript-draft/presentation », « skript-draft/derniere_version », ou l'ancien « 1.4.0 »)
    let mut groups: Vec<(String, Vec<String>)> = vec![(String::new(), list(&root))];
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, Vec<String>)>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut subs: Vec<String> = rd.filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).collect();
        subs.sort();
        for s in subs {
            let key = if rel.is_empty() { s.clone() } else { format!("{rel}/{s}") };
            let path = dir.join(&s);
            out.push((key.clone(), list(&path)));
            walk(&path, &key, out);
        }
    }
    walk(&root, "", &mut groups);
    for (k, files) in groups {
        code.push_str(&format!("  (\"{}\", &[", esc(&k)));
        for f in files {
            code.push_str(&format!("\"{}\", ", esc(&f)));
        }
        code.push_str("]),\n");
    }
    code.push_str("];\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("shots.rs"), code).unwrap();
}

