# PSD — robustesse, corpus et mesures hôte

- **Date** : 2026-12-26
- **Machine** : hôte Apple M4 (macOS), profil `--release`
- **Outil** : `cargo run -p pixelity-io --release --example io_bench -- --passes 1 --archive-passes 1`
- **Portée** : moteur `pixelity-io` en mémoire, sans pont FFI/Flutter ni stockage SAF. Les chiffres sont informatifs (aucun budget bloquant imposé pour PSD à ce stade).

## 1. Aller-retour PSD 12 MP (4000 × 3000)

- Document PSD RGB 8 bits à **1 calque raster plein 12 MP** + **image fusionnée** (2 × 48 Mio de pixels).
- Écriture `write_psd` (RLE PackBits, `luni`, ICC/résolution) puis relecture `read_psd`
  (RLE, ressources, calques, composite), avec vérification octet à octet des
  pixels du calque et du composite RGB (alpha fusionné = 255).

| Mesure (1 passe) | Valeur |
|---|---|
| Préparation hors mesure (calque + composite) | 23,4 ms |
| `write_psd` | **67,79 ms** |
| `read_psd` | **83,89 ms** |
| Taille PSD produite | **27 878 519 octets (26,59 Mo)** |
| Vérification pixels calque + composite | ✅ identique |

Budget indicatif du plan (`psd_compatibility.md` §4.4) : export PSD 12 MP ≤ 1,5 s
sur hôte Apple M4 — largement respecté ici pour l'écriture seule (67,79 ms hors
rendu composite/calques, qui seraient produits en amont par la session).

## 2. Robustesse et corpus

- **Mutations déterministes** (`core/pixelity-io/tests/psd.rs`,
  `fuzzing_deterministe_mutations_psd_sans_panique`,
  `import_strict_et_automatique_coherents_apres_mutations`) : troncatures,
  flips de bits, écrasements de zones et injections d'octets sur PSD RVB
  multi-calques, RLE, groupe/masque, niveaux de gris, indexé, CMJN et 16 bits ;
  aucune panique, erreurs toujours typées (`invalid_psd`, `psd_corrupt`,
  `psd_too_large`, `psd_missing_composite`, `unsupported_psd_feature`,
  `psd_conversion_required`).
- **Fixture de référence** : `core/pixelity-io/tests/fixtures/psd/group_mask.psd`
  générée avec `psd-tools` (groupe `lsct`, masques bitmap, nom Unicode) et
  relue/importée par les tests.
- **Validation croisée** : PSD produit par Pixelity relu par `psd-tools` 1.29
  (en-tête, calques, noms Unicode, mode de fusion, opacité, masque, groupe,
  composite) lors du développement ; PhotoCraft/GIMP/Krita restent à refaire
  sur une machine équipée.

## 3. Limites

- Pas de `cargo-fuzz` continu en CI ; pas de corpus Photoshop 2026/GIMP large.
- Mesures mono-thread, image synthétique très compressible ; les PSD réels
  (bruit, texte, masques complexes) produiront des tailles et durées supérieures.
- Pas encore de budget bloquant ni de mesure Android/SAF pour PSD.
- Les calques texte/vecteur/réglage/effets PSD restent convertis selon le
  périmètre P3.4 partiel (raster conservé ou fallback composite + rapport).
