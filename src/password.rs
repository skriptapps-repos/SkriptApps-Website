//! Port de src/lib/password.ts
pub const PASSWORD_RULES: [(&str, &str); 5] = [
    ("len", "8 caractères minimum"),
    ("upper", "Une majuscule"),
    ("lower", "Une minuscule"),
    ("digit", "Un chiffre"),
    ("special", "Un caractère spécial (ex. ! ? # @ $ %)"),
];

fn test(id: &str, p: &str) -> bool {
    match id {
        "len" => p.encode_utf16().count() >= 8,
        "upper" => p.chars().any(|c| c.is_uppercase()),
        "lower" => p.chars().any(|c| c.is_lowercase()),
        "digit" => p.chars().any(|c| c.is_ascii_digit()),
        "special" => p.chars().any(|c| !c.is_alphanumeric() && !c.is_whitespace()),
        _ => false,
    }
}

/// Retourne un message d'erreur, ou None si le mot de passe est valide
pub fn validate_password(p: &str) -> Option<String> {
    let missing: Vec<String> = PASSWORD_RULES.iter().filter(|(id, _)| !test(id, p)).map(|(_, l)| l.to_lowercase()).collect();
    if missing.is_empty() { None } else { Some(format!("Mot de passe trop faible. Il manque : {}.", missing.join(", "))) }
}

