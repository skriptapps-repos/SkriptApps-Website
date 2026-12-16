//! Port de src/lib/badges.ts
pub struct BadgeDef { pub id: &'static str, pub label: &'static str, pub emoji: &'static str, pub condition: &'static str }

pub const BADGES: [BadgeDef; 24] = [
    BadgeDef { id: "founder", label: "Fondateur", emoji: "👑", condition: "Jamais automatique : attribué par un administrateur." },
    BadgeDef { id: "cofounder", label: "Co-fondateur", emoji: "🌟", condition: "Jamais automatique : attribué par un administrateur." },
    BadgeDef { id: "administrator", label: "Administrateur", emoji: "🛡️", condition: "Avoir le rôle Administrateur (donné par un admin)." },
    BadgeDef { id: "moderator", label: "Modérateur", emoji: "🔨", condition: "Avoir le rôle Modérateur (donné par un admin)." },
    BadgeDef { id: "beta_emeritus", label: "Bêta-Testeur Émérite", emoji: "🧪", condition: "Avoir le rôle Bêta-testeur (candidature approuvée)." },
    BadgeDef { id: "bug_hunter", label: "Chasseur de Bugs", emoji: "🐛", condition: "10 bugs signalés puis résolus." },
    BadgeDef { id: "bug_exterminator", label: "Exterminateur de Bugs", emoji: "💥", condition: "5 bugs signalés puis résolus." },
    BadgeDef { id: "eagle_eye", label: "Œil de Lynx", emoji: "👁️", condition: "1 bug signalé puis résolu." },
    BadgeDef { id: "ideator", label: "Idéateur", emoji: "💡", condition: "10 idées proposées puis acceptées." },
    BadgeDef { id: "visionary", label: "Visionnaire", emoji: "🔭", condition: "5 idées proposées puis acceptées." },
    BadgeDef { id: "contributor", label: "Contributeur", emoji: "🤝", condition: "1 idée proposée puis acceptée." },
    BadgeDef { id: "translator", label: "Traducteur", emoji: "🌍", condition: "Attribué par un administrateur." },
    BadgeDef { id: "designer", label: "Designer", emoji: "🎨", condition: "Attribué par un administrateur." },
    BadgeDef { id: "windows_tester", label: "Testeur Windows", emoji: "💻", condition: "Attribué par un administrateur." },
    BadgeDef { id: "mentor", label: "Mentor", emoji: "🎓", condition: "10 solutions validées sur le forum d’aide." },
    BadgeDef { id: "ambassador", label: "Ambassadeur", emoji: "📣", condition: "Avoir 5 amis." },
    BadgeDef { id: "supporter", label: "Supporter", emoji: "💜", condition: "Avoir mis 10 cœurs sur des actualités." },
    BadgeDef { id: "pioneer", label: "Pionnier", emoji: "🚀", condition: "Faire partie des 20 premiers membres inscrits." },
    BadgeDef { id: "perfectionist", label: "Perfectionniste", emoji: "✨", condition: "Débloquer tous les autres badges, sauf Fondateur, Co-fondateur, Administrateur et Modérateur." },
    BadgeDef { id: "regular", label: "Habitué", emoji: "🌱", condition: "Compte créé depuis 30 jours." },
    BadgeDef { id: "loyal", label: "Fidèle", emoji: "🌿", condition: "Compte créé depuis 6 mois." },
    BadgeDef { id: "veteran", label: "Vétéran", emoji: "🏅", condition: "Compte créé depuis 1 an." },
    BadgeDef { id: "elder", label: "Ancien", emoji: "🌳", condition: "Compte créé depuis 2 ans." },
    BadgeDef { id: "dean", label: "Doyen", emoji: "🏰", condition: "Compte créé depuis 3 ans." },
];

pub fn badge_by_id(id: Option<&str>) -> Option<&'static BadgeDef> { BADGES.iter().find(|b| Some(b.id) == id) }

const ALWAYS_MYTHIC: [&str; 5] = ["founder", "cofounder", "administrator", "moderator", "perfectionist"];

/// "mythic" = dégradé animé · "gold" = or · "normal"
pub fn badge_tier(id: &str, pct: Option<f64>) -> &'static str {
    if ALWAYS_MYTHIC.contains(&id) || pct.map(|p| p < 1.0).unwrap_or(false) { return "mythic"; }
    if id == "beta_emeritus" || pct.map(|p| p < 10.0).unwrap_or(false) { return "gold"; }
    "normal"
}

pub fn fmt_pct(p: f64) -> String {
    if p < 10.0 { format!("{} %", format!("{:.1}", p).replace('.', ",")) } else { format!("{} %", (p + 0.5).floor() as i64) }
}

pub const PROTECTED_BADGES: [&str; 3] = ["founder", "cofounder", "administrator"];

