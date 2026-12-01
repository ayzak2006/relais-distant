//! Message envoyé par la visionneuse sur le canal de données WebRTC : identique sur toutes les
//! plateformes, seule l'injection (mac/win) diffère.

use serde::Deserialize;

#[derive(Deserialize, Debug)]
#[serde(tag = "k")]
pub enum InputMsg {
    /// Déplacement (coordonnées normalisées 0..1).
    #[serde(rename = "m")]
    Move { x: f64, y: f64 },
    #[serde(rename = "d")]
    Down { b: u8, x: f64, y: f64 },
    #[serde(rename = "u")]
    Up { b: u8, x: f64, y: f64 },
    /// Molette, en pixels.
    #[serde(rename = "w")]
    Wheel { dx: f64, dy: f64 },
    /// Touche physique (KeyboardEvent.code).
    #[serde(rename = "kd")]
    KeyDown { c: String },
    #[serde(rename = "ku")]
    KeyUp { c: String },
    /// Texte déjà composé (indépendant de la disposition du clavier du PC).
    #[serde(rename = "t")]
    Text { s: String },
    /// Demande d'image clé (gérée par la session).
    #[serde(rename = "kf")]
    KeyFrame,
    /// Relâche tout (perte de focus côté PC).
    #[serde(rename = "r")]
    Release,
}
