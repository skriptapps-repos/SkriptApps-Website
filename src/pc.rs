//! Port de src/lib/pc.ts : configuration PC structurée (profil et rapports de bug)
use crate::sb::PcConfig;
use std::collections::HashMap;

pub const PC_TYPES: [(&str, &str); 2] = [("desktop", "PC fixe"), ("laptop", "PC portable")];
pub const CPU_BRANDS: [&str; 5] = ["Intel", "AMD", "Apple", "Qualcomm", "Autre"];
pub const GPU_BRANDS: [&str; 5] = ["NVIDIA", "AMD", "Intel", "Apple", "Autre"];
pub const STORAGE_TYPES: [&str; 3] = ["SSD", "HDD", "SSHD (hybride)"];
pub const STORAGE_TECHS: [&str; 6] = ["NVMe (M.2)", "SATA", "UFS", "PCIe", "USB / externe", "Autre"];

/// Lit les champs pc_type, pc_cpu_brand, pc_cpu_model… d'un formulaire
pub fn read_pc_config(fd: &HashMap<String, String>) -> PcConfig {
    let get = |k: &str| fd.get(&format!("pc_{k}")).map(|v| v.trim().chars().take(60).collect::<String>()).filter(|v| !v.is_empty());
    PcConfig {
        r#type: get("type"), cpu_brand: get("cpu_brand"), cpu_model: get("cpu_model"), ram_size: get("ram_size"), ram_speed: get("ram_speed"),
        gpu_brand: get("gpu_brand"), gpu_model: get("gpu_model"), storage_type: get("storage_type"), storage_size: get("storage_size"), storage_tech: get("storage_tech"),
    }
}

fn join(p: &[&Option<String>]) -> String { p.iter().filter_map(|x| x.as_deref()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ") }
fn has(o: &Option<String>) -> bool { o.as_deref().map(|s| !s.is_empty()).unwrap_or(false) }

/// Lignes lisibles : [("Processeur", "Intel Core i7-13700K"), …]
pub fn describe_pc(c: Option<&PcConfig>) -> Vec<(String, String)> {
    let Some(c) = c else { return vec![] };
    let mut rows = vec![];
    if has(&c.r#type) {
        let t = c.r#type.as_deref().unwrap();
        rows.push(("Type".to_string(), PC_TYPES.iter().find(|(v, _)| *v == t).map(|(_, l)| l.to_string()).unwrap_or_else(|| t.to_string())));
    }
    if has(&c.cpu_brand) || has(&c.cpu_model) { rows.push(("Processeur".into(), join(&[&c.cpu_brand, &c.cpu_model]))); }
    if has(&c.ram_size) || has(&c.ram_speed) { rows.push(("Mémoire (RAM)".into(), [&c.ram_size, &c.ram_speed].iter().filter_map(|x| x.as_deref()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))); }
    if has(&c.gpu_brand) || has(&c.gpu_model) { rows.push(("Carte graphique".into(), join(&[&c.gpu_brand, &c.gpu_model]))); }
    if has(&c.storage_type) || has(&c.storage_size) || has(&c.storage_tech) {
        let a = join(&[&c.storage_type, &c.storage_size]);
        let parts: Vec<String> = [Some(a), c.storage_tech.clone()].into_iter().flatten().filter(|s| !s.is_empty()).collect();
        rows.push(("Stockage".into(), parts.join(" · ")));
    }
    rows
}

pub fn pc_one_line(c: Option<&PcConfig>) -> String {
    let rows = describe_pc(c);
    if rows.is_empty() { "non renseignée".to_string() } else { rows.iter().map(|(l, v)| format!("{l} : {v}")).collect::<Vec<_>>().join(" | ") }
}

