# Journal de preuves clean-room — M5 « Couleur et réglages »

- **Date** : 2026-12-14
- **Jalon** : M5
- **Périmètre** : espace de travail linéaire et profils ICC, 18 réglages du catalogue UI,
  calques de réglage non destructifs, presets et copier/coller, comparaison avant/après,
  histogramme 256 classes, aperçu temps réel des sliders.
- **Protocole applicable** : [`PROTOCOL.md`](PROTOCOL.md) (clean-room documentaire, sources
  publiques uniquement, aucune extraction de binaire ni d'asset).

## 1. Méthode et limites

Ce jalon poursuit la clean-room documentaire du projet : l'analyse s'appuie uniquement sur la
documentation publique du guide utilisateur (version 5.0, pages désignées par leur slug
`G:<slug>`, consultées et datées du 2026-12-14), sur l'inventaire fonctionnel interne
(`docs/FEATURES.md`) et sur le catalogue UI déjà créé par nos soins
(`ui/lib/domain/catalog.dart`).

Aucune capture de l'application de référence n'a été ouverte ou ajoutée pour M5, aucune
observation directe `O` n'a été produite au-delà des besoins fonctionnels déjà consignés dans
`docs/FEATURES.md` (`ADJ-14`, `ADJ-15`), et aucun fichier de `reference/` n'a été lu ou requis.
Aucun preset, profil, LUT, icône, police ou autre asset de l'application de référence n'est
utilisé : les cinq profils ICC sont construits à partir de primaires et transferts standards
publics, les LUT ne sont appliquées que si l'utilisateur charge son propre fichier `.cube` ou
`.3dl`, et les presets sont des jeux de valeurs définis par nous.

Les pages publiques ont été consultées pour comprendre l'intention, les paramètres généraux et
les concepts ; les comportements précis retenus sont reformulés dans les fiches M5 et les
formules des 18 réglages, de la couleur et de l'histogramme sont **définies par nous** pour
notre architecture (linéaire prémultiplié, alpha préservé, déterminisme CPU).

## 2. Sources publiques consultées (reformulées)

| Réf | Slug / origine | Consulté le | Observation générale retenue | Fiches liées |
|---|---|---|---|---|
| SRC-M5-01 | G:color-management | 2026-12-14 | Gestion des couleurs : espace de travail linéaire, profils ICC d'entrée/sortie et d'affichage. | CLR-01, CLR-04 |
| SRC-M5-02 | G:change-profile | 2026-12-14 | Changement du profil colorimétrique d'un document sans destruction de l'image source. | CLR-02 |
| SRC-M5-03 | G:color-depth | 2026-12-14 | Profondeur de couleur 8/16 bits et travail interne en précision supérieure. | CLR-03 |
| SRC-M5-04 | G:create-new-document | 2026-12-14 | Choix du profil colorimétrique à la création d'un document. | DOC-01 |
| SRC-M5-05 | G:exposure | 2026-12-14 | Exposition, luminosité, contraste, point noir et récupération des hautes lumières. | ADJ-02 |
| SRC-M5-06 | G:white-balance | 2026-12-14 | Balance des blancs par température, teinte verte/magenta et point gris. | ADJ-01 |
| SRC-M5-07 | G:levels | 2026-12-14 | Niveaux par canal : entrées/sorties noire et blanche, gamma. | ADJ-04 |
| SRC-M5-08 | G:curves | 2026-12-14 | Courbes tonales par canal RVB avec interpolation et lissage. | ADJ-05 |
| SRC-M5-09 | G:hue-saturation | 2026-12-14 | Teinte, saturation, luminance par bandes de couleur ; vibrance et protection des tons de peau. | ADJ-03 |
| SRC-M5-10 | G:clarity-texture | 2026-12-14 | Clarté et texture : micro-contraste local par plage tonale. | ADJ-06 |
| SRC-M5-11 | G:color-grade | 2026-12-14 | Étalonnage créatif par roues lift/gamma/gain selon ombres, tons moyens et hautes lumières. | ADJ-07 |
| SRC-M5-12 | G:channel-mixer | 2026-12-14 | Mélangeur de canaux : coefficients par canal de sortie, option monochrome. | ADJ-08 |
| SRC-M5-13 | G:monochrome | 2026-12-14 | Noir et blanc avec pondération des canaux et virage coloré. | ADJ-09 |
| SRC-M5-14 | G:remove-replace-color | 2026-12-14 | Remplacement de couleur par cible, tolérance et adoucissement. | ADJ-10 |
| SRC-M5-15 | G:invert | 2026-12-14 | Inversion par canal (RVB, canaux séparés, alpha), mode de fusion et opacité. | ADJ-11 |
| SRC-M5-16 | G:lut | 2026-12-14 | Application de LUT 3D `.cube`/`.3dl`, intensité, interpolation trilinéaire/tétraédrique. | ADJ-12 |
| SRC-M5-17 | G:sharpen | 2026-12-14 | Netteté : intensité, rayon, seuil, réduction des halos. | ADJ-17 |
| SRC-M5-18 | G:denoise | 2026-12-14 | Débruitage : bruit de luminance/couleur, préservation des détails, choix de moteur. | RTC-08 |
| SRC-M5-19 | G:deband | 2026-12-14 | Débanding : intensité et préservation des détails. | RTC-09 |
| SRC-M5-20 | G:adjustment-presets | 2026-12-14 | Presets de réglages réutilisables (presets propres en M5). | ADJ-13 |
| SRC-M5-21 | G:apply-adjustment | 2026-12-14 | Calques de réglage non destructifs appliqués aux calques inférieurs. | LYR-10 |
| SRC-M5-22 | G:histograms | 2026-12-14 | Histogramme par canal et luminance de l'image composée. | ADJ-18 |
| SRC-M5-23 | G:color-match | 2026-12-14 | Correspondance de couleurs entre images (statistiques, histogramme, points de contrôle). | AIM-04 |
| SRC-M5-24 | G:super-resolution | 2026-12-14 | Super-résolution par facteur avec options de débruitage/visages et moteur local ou serveur. | AIM-01 |
| SRC-M5-25 | `docs/FEATURES.md` `ADJ-14`/`ADJ-15` (source O, besoin fonctionnel) | 2026-12-14 | Copier/coller des réglages et comparaison avant/après. Aucune capture propriétaire ouverte ni réutilisée pour M5. | ADJ-14, ADJ-15 |
| SRC-M5-26 | `ui/lib/domain/catalog.dart` (catalogue interne) | 2026-12-14 | 18 descripteurs de réglages (libellés, plages, défauts, pas, choix), profils (`sRGB`, `Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Niveaux de gris`). | Toutes |

Les URL du guide suivent la base et les identifiants de l'annexe de `docs/FEATURES.md` ; les
liens sont reportés dans la table `Sources` de chaque fiche M5. Aucune citation de texte de
documentation n'est reproduite au-delà d'une reformulation courte ; aucune capture d'écran et
aucun asset ne sont committés.

## 3. Ce qui est défini par nous

Les éléments suivants ne sont pas attribués à la documentation publique : ils sont conçus
pour notre architecture, nos contraintes de performance Android et de clean-room, et sont
testables sur nos propres mires et goldens.

### Couleur et profils ICC

- Espace de travail **linéaire sRGB D65 `f32` prémultiplié** ; tuiles stockées en RGBA8 non
  prémultiplié encodées dans le profil du document ; frames de sortie encodées en sRGB 8 bits.
- Cinq profils `ColorProfile` à matrices/transferts purs dans `pixelity-core::color` :
  sRGB (primaires sRGB, transfert sRGB, D65), Display P3 (primaires DCI-P3, transfert sRGB,
  D65), Adobe RGB (primaires Adobe, gamma 563/256, D65), ProPhoto RGB (primaires ROMM,
  gamma 1,8, D50 adapté en Bradford vers D65) et Niveaux de gris (luminance Rec. 709 D65,
  transfert sRGB, réplication sur trois canaux) ; alpha droit → prémultiplication après
  décodage ; écrêtage déterministe dans le gamut sRGB de sortie.
- Adaptateur `pixelity-color` fondé sur `lcms2` : génération des profils ICC, conversion
  d'images RGBA8 (adaptateur hors chemin chaud) et **référence de validation** des conversions
  pures sur mires et corpus ; seuils **ΔE00 moyen ≤ 1,0 et maximal ≤ 3,0** (PLAN §7.1). Aucune
  dépendance `lcms2` dans `pixelity-core` ni dans `compose_tile`.
- Changement de profil **non destructif** : métadonnée d'interprétation stockée dans l'état et
  l'historique, commande `SetDocumentProfile`, invalidation plein canevas, aucune réécriture de
  tuile ; annulation/rétablissement restaure exactement le profil et le rendu. Les goldens
  M3/M4 sRGB restent pixel-exacts grâce au chemin sRGB existant conservé.

### Les 18 réglages du catalogue UI

Formules définies par nous (détail complet dans l'ADR-0023), toutes en linéaire prémultiplié
sur la couleur droite `x = (r/a, g/a, b/a)` avec alpha préservé et bornage `[0,1]` ; un
opérateur neutre n'est pas appliqué :

- `exposure` : gain `2^EV`, luminosité additive `B·0,25`, point noir normalisé, récupération
  des hautes lumières par `smoothstep`, contraste autour du pivot linéaire `0,18`
  (`×2^C`) ; option `preserveLuminance` appliquant le contraste à `Y` puis remise à l'échelle
  `Y'/Y`.
- `whiteBalance` : blanc planckien `(T, tint)` et adaptation de Bradford vers D65, défaut
  6500 K / tint 0 exactement neutre ; actions point gris/auto écrites dans les contrôles.
- `levels` : normalisation `[inBlack, inWhite]`, gamma `t^(1/γ)`, mise à l'échelle
  `[outBlack, outWhite]` par canal (`RVBA` = R/V/B liés, alpha inchangé).
- `curves` : table 1024 entrées par canal avec interpolation linéaire, Catmull-Rom borné ou
  Hermite monotone Fritsch–Carlson ; diagonale par défaut.
- `clarity` : deux flous gaussiens par tuile (`σ = 24 px` clarté, `1,5 px` texture), masques de
  plage tonale, luminance ajustée puis canaux remis à l'échelle.
- `hsl` : 8 bandes (rouge, orange, jaune, vert, cyan, bleu, violet, magenta) centrées sur
  leurs teintes, poids triangulaires lissés de demi-largeur `30° + 30°·overlap`, décalage de
  teinte, gain de saturation, offset de luminance.
- `vibrance` : saturation modulée par `(1 + saturation)·(1 + vibrance·(1 − S))`, protection
  des tons de peau dans `[15°, 50°]`.
- `colorBalance` : couleur de roue `couleur_HSV(hue) − Y`, poids ombres `(1−Y)²`, tons moyens
  `4Y(1−Y)`, hautes lumières `Y²`, lift additif, gamma par canal, gain multiplicatif, option
  de préservation de `Y`.
- `channelMixer` : matrice 3×3 ligne par canal de sortie, option monochrome.
- `monochrome` : poids normalisés dérivés de Rec. 709 et des curseurs R/V/B, virage par
  interpolation vers la teinte colorée normalisée en luminance.
- `colorReplace` : distance linéaire normalisée à la cible, poids `1 − smoothstep(tolerance,
  tolerance + softness)`, mélange vers la couleur de remplacement.
- `invert` : inversion canal par canal, alpha inversé uniquement pour le choix `Alpha` (seule
  exception à la préservation d'alpha), opacité/mode de fusion portés par le calque.
- `lut` : LUT 3D chargée par l'utilisateur, trilinéaire ou tétraédrique, mélange par
  `intensity` ; **sans fichier : identité documentée**.
- `sharpen` : masque flou gaussien sur `Y` (`σ = radius`), détail seuillé, réduction des
  halos par borne min/max locale 3×3, canaux remis à l'échelle.
- `denoise` : filtre bilatéral local en luminance/opposants, rayon 1 (`Rapide`) ou 2
  (`Qualité`, `IA locale` faute de modèle), `detail` pilote la préservation des contours.
- `deband` : bruit triangulaire déterministe haché sur les coordonnées, amplitude
  `strength/255` pondérée par l'inverse du gradient local.
- `colorMatch` : transfert de statistiques de Reinhard par canal (ou quantiles / points de
  contrôle), mélangé par `strength` ; **sans source/statistiques : identité documentée**.
- `superResolution` : **sans modèle ONNX : identité documentée** (aucun rééchantillonnage,
  dimensions inchangées en M5), contrôles conservés pour M8.

### Moteur et calques de réglage

- Module pur `pixelity_core::adjustments` : descripteurs et défauts alignés sur le catalogue UI,
  résolution `AdjustmentOp` depuis `AdjustmentInfo`, `ControlStore` et propriétaire
  `adj:<instance>` (valeurs absentes = défauts, valeurs non finies = défauts, valeurs bornées
  aux plages), `is_neutral`, `apply_buffer` ; aucun calcul d'image en Dart.
- Calque de réglage dans l'arbre de rendu : `NodeKind::Adjustment`, `LayerNode.adjustment`
  résolu depuis `AppliedAdjustment`/`ControlStore`, appliqué au tampon des calques inférieurs
  du même groupe avec opacité, masque et mode de fusion ; les groupes contenant un réglage
  sont isolés. Même opérateur et même tampon linéaire pour le viewport (`CpuRenderer`) et le
  rendu final (`compose_document`, goldens, export).
- Opérations spatiales (`clarity`, `sharpen`, `denoise`, `deband`) locales à la tuile 256×256
  avec bord répété : la troncature du voisinage aux bords internes de tuiles est une limite
  assumée et documentée, bornée par le rayon du noyau.
- `lut`, `colorMatch` et `superResolution` sans données/modèle sont des identités strictes
  exposées dans l'instantané et testées, pas des erreurs ni des approximations.

### Presets, copier/coller, avant/après et histogramme

- Presets propres portés par les descripteurs UI (`AdjustmentSpec`) ; copier/coller des
  contrôles d'un propriétaire `adj:<instance>` ; application atomique via
  `ApplyAdjustmentWithControls` (défauts + dérogations initiales, une seule entrée
  d'historique, undo/redo restaure l'ensemble calque + instance + contrôles).
- Avant/après par booléen `previewBypass` dans `SessionState`, l'instantané et le FFI : le
  compositeur omet les opérateurs de réglage (sans toucher aux calques, contrôles, historique
  ni au profil), invalide plein canevas ; le canevas Flutter ne filtre plus la frame Rust
  avec l'ancien `ColorFilter` Dart (celui-ci reste limité au double local/fallback).
- Aperçu temps réel : chaque mutation de contrôle incrémente `render_revision` et marque le
  plein canevas sale ; anti-rebond Flutter ~16 ms sur les demandes de frame pour viser
  ≥ 30 fps, relâchement du curseur = dernière frame immédiate.
- Histogramme `pixelity-core::histogram` : 256 classes par canal R, V, B et luminance
  `round(0,2126·R + 0,7152·V + 0,0722·B)` sur RGBA8 sRGB, pixels d'alpha nul ignorés ;
  calculé **à la demande** par l'acteur à partir de la frame rendue du document (pas dans
  l'instantané, pas à chaque glissement), résultat obsolète ignoré côté UI.
- Contrat FFI **0.5.0** : commandes `applyAdjustmentWithControls`, `setPreviewBypass`,
  `setDocumentProfile`, `computeHistogram` ; snapshot enrichi (profil, `preview_bypass`,
  contrôles) ; DTO plats ; `MockSession` aligné.

### Tests, goldens et limites

- Tests unitaires `pixelity-core` : neutralité des 18 réglages aux défauts, parité des
  descripteurs avec le catalogue UI, formules sur mires (aplats, dégradés, alpha, extremums),
  `ControlStore` et préfixe `adj:<instance>` (pas de collision `adj:a`/`adj:ab`), calques de
  réglage masqués/opacité/blend/groupes isolés, undo/redo exact, `previewBypass`, histogramme
  (alpha nul, bornes 0/255, image vide), LUT/colorMatch/superResolution en identité.
- Tests `pixelity-color` / couleur : aller-retour et identité sRGB, conversions par profil
  comparées à `lcms2` sur mires synthétiques et corpus, **ΔE00 moyen ≤ 1,0 et max ≤ 3,0**,
  changement de profil non destructif et réversible.
- Goldens M5 : sorties de notre moteur sur documents synthétiques dont nous détenons les
  droits (mires de couleur, dégradés, alpha, portrait libre ou synthétique), plus
  non-régression des goldens M3 et M4 (chemin sRGB exact, aucune régression géométrique).
- Tests session/FFI/Flutter : atomicité preset/coller (une entrée d'historique), bascule
  avant/après exacte, absence de double filtre Dart sur frame Rust, invalidation et
  `render_revision`, requête d'histogramme débouncée, parité `MockSession`/FFI.
- Performance : slider de réglage ≥ 30 fps en preview écran, application d'un réglage pleine
  résolution 12 MP ≤ 300 ms (PLAN §6), pas de régression des budgets pan/zoom/trait.
- Limites assumées : écrêtage hors gamut sRGB des profils larges (ProPhoto/Adobe RGB) et
  affichage grand gamut différé ; profile ICC personnalisés importés hors M5 (M6) ; coutures
  possibles aux bords de tuiles sur les réglages spatiaux ; `lut`/`colorMatch`/
  `superResolution` sans données/modèle = identité ; `clip` de la maquette M1 sans effet
  moteur ; 18 réglages du catalogue couverts (la mention « 24 réglages » du plan est un écart
  de comptage à refléter dans la parité) ; histogramme non temps réel pendant un glissement.

## 4. Ce qui n'a pas été fait (garanties clean-room)

- [x] Aucune décompilation, désassemblage, inspection de binaire ou dump mémoire.
- [x] Aucune extraction d'icône, illustration, police, son, template, preset, LUT ou autre
      ressource de l'application de référence.
- [x] Aucune rétro-ingénierie du format `.pxd` ou d'un format non documenté.
- [x] Aucune copie de code ou de nom d'API interne de l'application de référence.
- [x] Aucune reproduction de texte de documentation au-delà d'une reformulation courte.
- [x] Aucune capture d'écran de l'application de référence ni aucun asset extrait n'est
      ajouté au dépôt ; aucun fichier de `reference/` n'est requis par le code, les tests ou
      la documentation M5.
- [x] Aucun vocabulaire de marque dans les libellés d'interface : les libellés proviennent du
      catalogue propre (`Exposition`, `Balance des blancs`, `Niveaux`, `Courbes`, `Clarté et
      texture`, `Teinte, saturation, luminance`, `Vibrance`, `Étalonnage`, `Mélangeur de
      canaux`, `Noir et blanc`, `Remplacement de couleur`, `Inversion`, `LUT`, `Netteté`,
      `Débruitage`, `Débanding`, `Correspondance de couleurs`, `Super résolution`, `sRGB`,
      `Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Niveaux de gris`).
- [x] Presets, profils ICC, formules et histogramme définis par nos soins ; les seules
      données tierces sont des standards publics (primaires/transferts, fichiers LUT chargés
      par l'utilisateur, dépendance `lcms2` sous licence MIT compatible).
- [x] Livrables documentaires M5 limités aux nouveaux fichiers `docs/adr/0022` à `0024` et à
      ce journal, ainsi qu'à la mise à jour de l'index `docs/adr/README.md` ; `docs/PLAN.md`,
      `docs/ARCHITECTURE.md`, `docs/PARITY.md` et les fiches de specs M5 (lot distinct) ne
      sont pas modifiés par ce lot.
- [x] Aucun marqueur de tâche en attente ni écart implicite : les différences assumées sont
      explicitées dans chaque fiche et dans les ADR-0022, ADR-0023 et ADR-0024.

## 5. Livrables documentaires M5

| Livrable | Chemin | Statut |
|---|---|---|
| ADR | [`0022`](../adr/0022-couleur-lineaire-profils-icc.md), [`0023`](../adr/0023-moteur-reglages-non-destructifs.md), [`0024`](../adr/0024-preview-temps-reel-avant-apres-histogramme.md) | accepté |
| Journal | ce document | rédigé le 2026-12-14 |
| Spécifications M5 | `docs/analysis/specs/M5/` (`ADJ-01` à `ADJ-18`, `CLR-01` à `CLR-03`, `AIM-01`/`AIM-04`, `DOC-01`, lot séparé) | lot distinct |

## 6. Vérification documentaire

| Date | Contrôle | Résultat |
|---|---|---|
| 2026-12-14 | Sources datées et slugs `G:` cohérents avec `docs/FEATURES.md` | conforme |
| 2026-12-14 | Paramètres et libellés alignés sur `ui/lib/domain/catalog.dart` (18 réglages, 5 profils, plages, défauts, pas) | conforme |
| 2026-12-14 | Formules des 18 réglages, identités sans données/modèle, limites spatiales et profil documentées | conforme |
| 2026-12-14 | Liens relatifs entre ADR, journal et protocole vérifiés | conforme |
| 2026-12-14 | Absence de vocabulaire de marque dans les libellés UI, aucune capture/asset M5, aucun marqueur de tâche en attente | conforme |
| 2026-12-14 | Lot initial ADR/journal/spécifications : aucun fichier de code modifié ; `docs/PLAN.md`, `docs/ARCHITECTURE.md`, `docs/PARITY.md` intacts à ce lot ; seul `docs/adr/README.md` existant mis à jour | conforme (clôture ci-dessous) |
| 2026-12-14 | Clôture documentaire M5 : `docs/M5.md` créé, PLAN/ARCHITECTURE/PARITY/READMEs et 9 fiches de specs finalisés (statuts, vérifications, remarque `strength` corrigée) ; 443 tests Rust, 47 tests Flutter (+6 captures ignorées), 19 tests FFI Dart, 24 goldens (8 M5), ΔE00 mesurés (≤ 0,0142 moyen / ≤ 0,8835 max sur le corpus ; ≤ 0,005 / ≤ 0,619 contre `lcms2`), bench 26,91 ms preview / 208,99 ms 12 MP | conforme |
