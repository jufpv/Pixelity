# Journal de preuves clean-room — M8 « Retouche classique et effets »

- **Date** : 2026-12-15 (premier audit 2026-12-16 sur `a57ce0c` ; second audit après fusion dans `main`, base `bc51d9a`)
- **Jalon** : M8 (intégré de bout en bout sur hôte au commit `bc51d9a`, limites ciblées restantes)
- **Périmètre** : réparation/clone (PatchMatch classique), brosses de retouche
  (éclaircir/assombrir, netteté/adoucir, saturation), estompe, warp/reshape, débruitage et
  débandage classiques, actions automatiques (super-résolution classique, détourage, amélioration
  automatique, recadrage/redressement automatiques) et pile d'effets non destructifs (31 effets
  du catalogue).
- **Protocole applicable** : [`PROTOCOL.md`](PROTOCOL.md) (clean-room documentaire, sources
  publiques uniquement, aucune extraction de binaire ni d'asset).

## 1. Méthode et limites

Ce jalon poursuit la clean-room documentaire du projet : l'analyse s'appuie uniquement sur la
documentation publique du guide utilisateur (version 5.0, pages désignées par leur slug
`G:<slug>`, consultées et datées du 2026-12-15), sur l'inventaire fonctionnel interne
(`docs/FEATURES.md`), sur le catalogue UI interne (`ui/lib/domain/catalog.dart`), sur
l'architecture (`docs/ARCHITECTURE.md`), sur les opérateurs/contrats internes existants
(`core/pixelity-core/src/adjustments.rs`, modules M8 en cours `retouch.rs`, `auto_retouch.rs`,
`effects.rs`) et sur des **concepts algorithmiques publics** (PatchMatch, filtre bilatéral,
diffusion harmonique, noyau flou, gradients/Sobel/Hough, k-means, percentiles/gray-world,
Lanczos, Voronoï, Kuwahara, bruit de valeur/fBm, tramage TPDF, OKLab).

Aucune capture de l'application de référence n'a été ouverte ou ajoutée pour M8, aucune
observation directe `O` n'a été produite au-delà des besoins fonctionnels déjà consignés dans
`docs/FEATURES.md`, et aucun fichier de `reference/` n'a été lu ou requis. Aucun modèle IA,
poids ONNX, preset, motif, image, masque, police ou autre ressource de l'application de
référence n'a été extrait, téléchargé ou réutilisé. Aucune décompilation, désassemblage,
inspection de binaire ou rétro-ingénierie de format n'a été effectuée. Les bibliothèques
utilisées restent celles déjà validées par `cargo deny` (`tiny-skia`, `lyon`, `cosmic-text`,
`swash`, `i_overlay`, `rayon`, `png` en test) ; **aucune dépendance ONNX/ML n'est ajoutée au
build M8**. `pixelity-ml` demeure un crate socle feature-gated, non requis, réservé à M11.

Les pages publiques ont été consultées pour comprendre l'intention, les contrôles et les
contraintes ; les algorithmes classiques, formules, seuils, bornes, halos, graines et
décisions d'architecture sont **définis par nous** dans les fiches `docs/analysis/specs/M8/`
et l'ADR-0033, et testés sur nos propres mires synthétiques et photos libres.

## 2. Sources publiques consultées (reformulées)

| Réf | Slug / origine | Consulté le | Observation générale retenue | Fiches / ADR liés |
|---|---|---|---|---|
| SRC-M8-01 | G:repair | 2026-12-15 | Réparation (suppression d'objet, modes de retouche/correcteur) et tampon de clonage avec source, alignement et échantillonnage des calques. | RTC-01, RTC-02, ADR-0033 |
| SRC-M8-02 | G:lighten-darken | 2026-12-15 | Pinceaux d'éclaircissement/assombrissement locaux : exposition et plage tonale. | RTC-03, ADR-0033 |
| SRC-M8-03 | G:sharpen-soften, G:saturation-brush | 2026-12-15 | Pinceaux locaux de netteté/adoucissement et de saturation/désaturation avec force. | RTC-04, RTC-06, ADR-0033 |
| SRC-M8-04 | G:smudge, G:reshape, G:warp | 2026-12-15 | Estompe avec taille/force et option de peinture avec les doigts ; déformation locale par pinceau (pousser, tirer, contracter, expanser, tourner). | RTC-05, RTC-07, ADR-0033 |
| SRC-M8-05 | G:denoise, G:deband | 2026-12-15 | Débruitage luminance/couleur avec préservation des détails et choix de moteur ; débanding avec intensité et préservation des détails. | RTC-08, RTC-09, ADR-0033 |
| SRC-M8-06 | G:super-resolution | 2026-12-15 | Agrandissement par facteur ×1,5 à ×4, réduction de bruit, option visages, moteur local/serveur. | AIM-01, ADR-0033 |
| SRC-M8-07 | G:remove-background | 2026-12-15 | Suppression automatique de l'arrière-plan produisant un masque modifiable ensuite. | AIM-02, ADR-0033 |
| SRC-M8-08 | G:auto-enhance, G:auto-crop, G:crop-straighten | 2026-12-15 | Amélioration automatique de la couleur ; recadrage/redressement automatiques (horizon) ; recadrage/redressement non destructif. | AIM-03, AIM-05, ADR-0033 |
| SRC-M8-09 | G:blur, G:distortion, G:sharpen-effect, G:effect-categories, G:effects, G:fill | 2026-12-15 | Catégories d'effets (flous, distorsions, netteté, couleur, tuilage, stylisation, demi-teintes, générateurs, autres), application/empilement non destructif, remplissages. | EFF-01 à EFF-11, ADR-0033 |
| SRC-M8-10 | `docs/FEATURES.md` `EFF-01` à `EFF-11`, `RTC-01` à `RTC-10`, `AIM-01` à `AIM-05` (source O, besoin fonctionnel) | 2026-12-15 | Inventaire des capacités visées, cibles MVP/V1/V2 et notes (classique en M8, IA locale optionnelle en M11) ; aucune capture propriétaire ouverte ni réutilisée. | Toutes fiches M8, ADR-0033 |
| SRC-M8-11 | `ui/lib/domain/catalog.dart` (catalogue interne) | 2026-12-15 | Outils `clone`, `repair`, `smudge`, `dodge`, `burn`, `sharpenBrush`, `softenBrush`, `saturate`, `warp` et leurs contrôles ; réglages `denoise`, `deband`, `superResolution` ; **31 effets** (catégories, identifiants, plages, défauts) ; outil `crop` (angle ±45°, ratios). | Toutes fiches M8, ADR-0033 |
| SRC-M8-12 | `core/pixelity-core/src/{adjustments.rs,retouch.rs,auto_retouch.rs,effects.rs,lib.rs}` (contrats internes M5/M8) | 2026-12-15 | Descripteurs M5 alignés sur `denoise`/`deband`/`superResolution` (repli classique, identité sans modèle) ; socles purs M8 `retouch`/`auto_retouch`/`effects` en cours d'implémentation ; aucune dépendance ML. | RTC-08, RTC-09, AIM-01, EFF-01 à EFF-11, ADR-0033 |
| SRC-M8-13 | `docs/PLAN.md` §5 (M8, M11), `docs/ARCHITECTURE.md` §1–§3, §7, ADR-0017/0019/0020/0021/0023/0029 | 2026-12-15 | M8 classique déterministe sans ML, M11 ONNX optionnel derrière port avec repli ; cœur pur, tuiles 256², linéaire prémultiplié, historique COW, gestes coalescés, crop non destructif, assets par révision. | Toutes fiches M8, ADR-0033 |
| SRC-M8-14 | Concepts et standards publics : PatchMatch (Barnes et al. 2009), filtres bilatéraux/guidés, diffusion harmonique, Sobel/Hough, k-means, gray-world/percentiles, Lanczos, Voronoï, Kuwahara, bruit de valeur/fBm, TPDF, OKLab | 2026-12-15 | Concepts algorithmiques classiques utilisés comme inspiration fonctionnelle ; aucune implémentation tierce, aucun code ou preset copié, aucune donnée d'entraînement. | RTC-01 à RTC-09, AIM-01/02/03/05, EFF-01 à EFF-11, ADR-0033 |

Les URL du guide suivent la base et les identifiants de l'annexe de `docs/FEATURES.md` ;
aucune citation de texte de documentation n'est reproduite au-delà d'une reformulation courte ;
aucune capture d'écran, image, police, modèle ou autre asset propriétaire n'est committé.

## 3. Ce qui est défini par nous

Les éléments suivants ne sont pas attribués à la documentation publique : ils sont conçus pour
notre architecture, nos contraintes de licence, de clean-room et de performance Android, et
sont testables sur nos propres mires et documents. Détail complet dans les fiches M8 et
l'[ADR-0033](../adr/0033-retouche-classique-m8-et-effets.md).

### Retouche raster réversible (ADR-0033)

- **Réparation (RTC-01)** : PatchMatch local déterministe borné à une ROI (patch `7×7`,
  itérations bornées, propagation + recherche hachée à rayon décroissant, pyramide grossier→fin,
  score SSD pondéré alpha sur pixels connus, vote de patchs en ordre ligne par ligne, tie-break
  lexicographique) ; modes `Objet` (contexte élargi + priorité au fond), `Réparation` (contexte
  immédiat) et `Correcteur` (haute fréquence PatchMatch + basse fréquence harmonique bornée).
  Aucun modèle d'inpainting.
- **Clone (RTC-02)** : tampon source figé au début du trait, vecteur source aligné/non aligné,
  couverture par maximum par trait (pas de double effet lié à la vitesse), échantillonnage au
  plus proche voisin, dureté radiale, `sampleAll`, composition prémultipliée.
- **Brosses (RTC-03/04/06)** : profil radial doux fixe, pas de stamp constant, couverture par
  maximum ; éclaircir/assombrir par exposition `±2 EV·exposure·w·m_range(Y)` avec masques
  tonaux `(1−Y)²`, `4Y(1−Y)`, `Y²` en linéaire ; netteté/adoucir par flou gaussien local
  `σ = clamp(size/12, 0,6, 4)` sur instantané figé et clamp des halos 3×3 ; saturation par
  étirement du chroma autour de la luminance (teinte et luminance conservées avant écrêtage) ;
  alpha inchangé, une entrée d'historique par trait.
- **Estompe / warp (RTC-05/07)** : estompe par tampon porté prémultiplié et stamps séquentiels
  à pas fixe (`finger = 1` initialise/mélange avec la couleur d'avant-plan, `finger = 0`
  prélève l'image) ; warp par champ de déplacement accumulé (Pousser/Tirer/Contracter/Expanser/
  Tourner), appliqué une seule fois en fin de geste par mapping inverse à point fixe (2
  itérations) et échantillonnage bilinéaire ; résultats indépendants de la cadence des
  événements pointeur pour un même tracé géométrique.
- **Réversibilité** : modification des tuiles du calque actif uniquement dans l'empreinte
  (∩ sélection), snapshots COW avant/après, une entrée d'historique par geste/réparation ;
  refus sans mutation sur calque verrouillé/absent/non raster ; halo/empreinte pour éviter les
  coutures de tuiles.

### Débruitage, débandage et automatisation classique

- **Débruitage (RTC-08)** : filtre bilatéral borné en luminance/opposants Rec. 709
  (`Rapide` rayon 1 / 3×3, `Qualité` rayon 2 / 5×5), `σ_r` piloté par `detail` (plus `detail`
  est élevé, plus les contours sont préservés), mélange par `luminance`/`chroma`, alpha
  inchangé ; `IA locale` = repli exact `Qualité` en M8 sans modèle ni réseau.
- **Débanding (RTC-09)** : lissage gaussien 3×3 doux pondéré par la platitude locale (Sobel
  sur luminance encodée) + tramage TPDF déterministe (deux hachages entiers splitmix64 par
  pixel/canal, amplitude `strength·1,5/255·w_g`), quantification 8 bits par arrondi
  déterministe ; aucune horloge, aucun RNG global ; opérateur non destructif de la pile de
  réglages/effets.
- **Super-résolution (AIM-01)** : validation du facteur et garde-fou mémoire (> 100 MP refusé),
  débruitage classique léger optionnel, rééchantillonnage Lanczos-3 séparable en prémultiplié
  linéaire avec halo de 3 px pour le rendu par tuiles, léger renforcement de luminance (sans
  détail inventé) ; `face` sans effet et `engine = Serveur` refusé en M8 ; original restaurable
  par undo.
- **Détourage (AIM-02)** : modèle de fond par bande de bordure en OKLab (k-means déterministe
  à initialisation par quantiles, 8 itérations), carte de probabilité par distance aux centres,
  propagation géodésique déterministe depuis les bords (file ordonnée `(coût, y, x)`),
  nettoyage morphologique 3×3 et suppression des petites composantes, raffinement des bords
  par filtre guidé/bilatéral + feather ; sortie = **masque de calque doux éditable**, non
  destructif, garde-fous si le fond couvre presque tout ou presque rien.
- **Amélioration automatique (AIM-03)** : statistiques déterministes sous-échantillonnées
  (percentiles de luminance, moyennes RGB robustes), balance des blancs gray-world robuste
  normalisée en luminance, exposition vers une médiane cible avec bornes et `preserveTone`,
  recadrage doux des points noir/blanc, vibrance/saturation modérée si image terne ; appliquée
  via les **réglages non destructifs M5** (`whiteBalance`, `exposure`, `levels`/`curves`,
  `vibrance`), une entrée d'historique, aucune écriture de pixels.
- **Recadrage/redressement automatiques (AIM-05)** : luminance réduite ≤ 512 px, gradients de
  Sobel filtrés, accumulateur de Hough sur `θ ∈ [−15°, +15°]` pas 0,25°, choix d'angle avec
  tie-break déterministe et seuil de confiance (0° prudent sous 0,35), plus grand rectangle
  inscrit après rotation, élagage des bords uniformes, contrainte de ratio optionnelle ;
  application par le **crop affine non destructif** ADR-0021, angle borné ±45°.

### Effets et pile non destructive

- **31 opérateurs classiques déterministes** (identifiants/contrôles alignés sur
  `catalog.dart`) : flous gaussien/mouvement/radial/zoom/bokeh/objectif ; distorsions
  bosselage/contraction/tourbillon/verre/ondulation/déplacement ; netteté masque flou/bords ;
  couleur vintage/traitement croisé/passage au blanc/sépia ; tuilage/kaléidoscope/décalage ;
  postérisation/bande dessinée/huile/cristallisation ; demi-teintes points/lignes ; nuages/
  bruit ; vignettage/lueur. Formules, échantillonnages bornés, noyaux précalculés, échelles,
  hachages et graines sont définis par nous ; `displace` sans carte = identité documentée ;
  `clouds.seed` explicite et `noise` à graine fixe par instance ; aucun RNG global ni horloge.
- **Pile déclarative non destructive (EFF-11)** : instances `{id, effectId, controls, enabled}`
  ordonnées sur calque/calque d'effet, sérialisées dans `.imgn` ; effets appliqués au contenu
  du calque avant opacité/masque/transformation/fusion ; édition/activation/réordonnancement/
  suppression réversibles par snapshot COW, glissements coalescés ; « rastériser » explicite et
  annulable.
- **Tuiles, halos et cache** : évaluation par tuiles 256² avec halo égal au support spatial
  maximal de l'effet ou tampon étendu ; cache par révision/empreinte et paramètres résolus,
  invalidation ciblée, parallélisme `rayon` déterministe ; golden multi-tuiles vs plein buffer.
- **EFF-09/EFF-10** : remplissages portés par les outils/calques de remplissage et dégradé
  existants (motif propre ou fourni) ; presets d'effets = jeux de paramètres **définis par
  nous**, aucune ressource propriétaire.

### M11 — frontière et repli

- Aucun `ort`, modèle, poids, téléchargement ou appel réseau en M8 ; `pixelity-ml` reste un
  socle feature-gated.
- M11 branchera des ports optionnels dans `pixelity-app` (débruitage, segmentation/détourage,
  super-résolution, suggestion d'amélioration) implémentés par `pixelity-ml` si un modèle local
  compatible est installé (< 30 Mo, licence permissive, téléchargement optionnel) ; en cas
  d'absence/échec/refus, **repli intégral** sur les algorithmes classiques M8 décrits ci-dessus
  et dans les fiches. Les données persistées restent des effets/masques/réglages standard,
  annulables et modifiables.

### Limites assumées

- Qualité classique inférieure aux modèles sur cas sémantiques difficiles (cheveux, fonds
  complexes, bruit structuré, détail réel en super-résolution) ; `face` et `engine = Serveur`
  sans effet/refusés en M8 ; pas de détection de visage/sujet.
- PatchMatch borné à une ROI (garde-fou mémoire/temps) peut manquer de contexte global sur de
  très grandes zones.
- Brosses, clone, estompe et warp écrivent le calque actif (réversibles par undo, pas par pile
  d'effets) ; le travail sur calque dupliqué est recommandé.
- Effets spatiaux : approximations esthétiques à échantillonnage borné, coût de halo, budget
  < 2 s / 12 MP à mesurer ; aucun GPU en M8 (viewport GPU M9).
- RTC-10 (décontamination) et AIM-04 (correspondance de couleurs) restent V2 hors lot M8.
- Implémentation M8 **partielle / en cours** au 2026-12-16 : les noyaux purs et les outils de
  retouche sont livrés et testés localement ; la pile d'effets non destructive n'est pas
  intégrée, les actions automatiques sont en cours d'intégration, `bokeh` dépasse le budget
  12 MP, et plusieurs formules/sémantiques diffèrent des fiches. Voir §7 (audit) et
  [`docs/M8.md`](../M8.md).

## 4. Ce qui n'a pas été fait (garanties clean-room)

- [x] Aucune décompilation, désassemblage, inspection de binaire ou dump mémoire.
- [x] Aucune extraction d'icône, illustration, police, son, template, preset, LUT, motif,
  modèle ou autre ressource de l'application de référence ; presets d'effets et motifs propres
  définis par nous.
- [x] Aucune rétro-ingénierie du format `.pxd` ou d'un format non documenté ; `.imgn` reste
  notre format ZIP documenté (ADR-0026), étendu de façon déclarative pour la pile d'effets.
- [x] Aucune copie de code, de nom d'API interne ou d'implémentation tierce ; les concepts
  algorithmiques publics (PatchMatch, bilatéral, Lanczos, Hough, etc.) sont reformulés et
  réimplémentés par nos soins.
- [x] Aucune reproduction de texte de documentation au-delà d'une reformulation courte.
- [x] Aucune capture d'écran de l'application de référence ni aucun asset extrait n'est ajouté
  au dépôt ; aucun fichier de `reference/` n'est requis par le code, les tests ou la doc M8.
- [x] Aucun vocabulaire de marque dans les libellés ou le code ; identifiants d'effets/outils
  génériques alignés sur le catalogue interne.
- [x] Aucune dépendance ONNX/ML obligatoire en M8 ; aucune nouvelle dépendance native lourde ;
  bibliothèques existantes permissives validées par `cargo deny`.
- [x] Livrables documentaires de ce lot limités aux nouveaux fichiers
  `docs/analysis/specs/M8/*`, `docs/adr/0033-retouche-classique-m8-et-effets.md`, ce journal,
  et à la mise à jour de l'index `docs/adr/README.md` ; `docs/PLAN.md`, `docs/PARITY.md`,
  `docs/FEATURES.md`, `README.md`, `docs/M7.md`, le code et les versions ne sont pas modifiés
  par ce lot.
- [x] Écarts et limites assumés explicités dans chaque fiche, l'ADR-0033 et ce journal ; aucun
  marqueur de tâche en attente implicite (l'état « implémentation en cours » est explicite).

## 5. Livrables documentaires M8

| Livrable | Chemin | Statut |
|---|---|---|
| Spécifications M8 | `docs/analysis/specs/M8/` : [`RTC-01-02`](../analysis/specs/M8/RTC-01-02-reparation-clone.md), [`RTC-03-04-06`](../analysis/specs/M8/RTC-03-04-06-brosses-retouche.md), [`RTC-05-07`](../analysis/specs/M8/RTC-05-07-estompe-deformation.md), [`RTC-08-09`](../analysis/specs/M8/RTC-08-09-debruitage-debanding.md), [`AIM-01-02-03-05`](../analysis/specs/M8/AIM-02-03-05-actions-automatiques.md), [`EFF-01-11`](../analysis/specs/M8/EFF-01-11-effets.md) | rédigées ; statuts, critères et écarts mis à jour à l'audit du 2026-12-16 |
| ADR | [`0033`](../adr/0033-retouche-classique-m8-et-effets.md) — « M8 : retouche classique déterministe, effets CPU purs et ML optionnel en M11 » | accepté (non modifié par l'audit ; note : il mentionne « 8 catégories » alors que le catalogue en compte 9) |
| Journal | ce document | rédigé le 2026-12-15, audit ajouté le 2026-12-16 |
| Rapport de jalon | [`docs/M8.md`](../M8.md) | créé à l'audit du 2026-12-16 (statut partiel, preuves, écarts, reste à faire) |
| Index ADR | [`docs/adr/README.md`](../adr/README.md) | ligne 0033 ajoutée, lignes existantes conservées |

## 6. Vérification documentaire

| Date | Contrôle | Résultat |
|---|---|---|
| 2026-12-15 | Sources datées et slugs `G:` cohérents avec l'annexe de `docs/FEATURES.md` | conforme |
| 2026-12-15 | Contrôles/identifiants des outils et des 31 effets alignés sur `ui/lib/domain/catalog.dart` | conforme |
| 2026-12-15 | Décisions cohérentes avec `docs/PLAN.md` §5 (M8 classique, M11 IA locale optionnelle), `docs/ARCHITECTURE.md` et le protocole clean-room | conforme |
| 2026-12-15 | Aucune dépendance ML/ONNX ajoutée en M8, repli classique documenté pour `denoise`/`superResolution` et les actions automatiques | conforme |
| 2026-12-15 | Liens relatifs entre ADR, journal et fiches vérifiés ; aucun vocabulaire de marque, aucun asset/modèle propriétaire | conforme |
| 2026-12-15 | Lot limité aux fichiers possédés : `docs/analysis/specs/M8/*`, `docs/adr/0033-*.md`, `docs/adr/README.md`, `docs/clean-room/JOURNAL-M8.md` | conforme |
| 2026-12-16 | Audit d'état — tests locaux ciblés M8 et documentation sincère | conforme (voir §7) |

## 7. Premier audit d'état du 2026-12-16 sur `a57ce0c` (historique, avant fusion)

- **Base auditée** : commit `a57ce0c` + modifications non committées de l'arbre de travail
  observées pendant l'audit (`effects_panel.dart`/test UI du panneau ; intégration en cours
  des actions automatiques dans `command.rs`, `session.rs`, `adjustments.rs`, `pixelity-ffi`,
  `auto_actions_panel.dart` et tests ; réécriture en cours de `retouch.rs`
  PatchMatch/`CloneSource`/modes/halos). Les constats ci-dessous portent sur le commit
  `a57ce0c` et signalent ces travaux non committés, non validés par cet audit. Aucun code ni
  test n'a été modifié par cet audit ; seuls `docs/M8.md`, ce journal, `docs/analysis/specs/M8/*`,
  `docs/PARITY.md`, `docs/FEATURES.md` (mentions M8) et `README.md` (mentions M8) l'ont été.
- **Tests exécutés le 2026-12-16** :
  - Rust ciblé M8 : `m8_retouch.rs` core 20, `m8_effects.rs` 30, `m8_auto_retouch.rs` 16,
    `m8_catalog_parity.rs` 5, `pixelity-app/tests/m8_retouch.rs` 4 = **75 verts** ;
  - `cargo test --workspace` : **647 verts**, 0 échec (inclut les modifications non
    committées en cours d'intégration) ;
  - Flutter M8 : `m8_catalog_parity_test.dart` 3, `m8_effects_panel_test.dart` 10,
    `m8_retouch_test.dart` 9, `m8_retouch_tools_test.dart` 2 = **24 verts** ;
  - `flutter test` complet : **232 verts, 6 captures ignorées** ; `flutter analyze` : aucun
    problème ;
  - benchmark `m8_bench` non relancé sur le commit de tête : chiffres repris de
    `docs/benchmarks/M8-cpu.md` (campagne antérieure au commit de tête, à refaire).
- **Constat livré / vérifié** :
  - noyaux purs retouche, automatique et effets présents et déterministes ;
  - 9 outils de retouche accessibles dans l'UI/le rail, gestes streamés, une entrée
    d'historique par geste, undo/redo exacts, refus calque verrouillé/masqué/non raster ;
  - 31 effets : catalogue/contrôles/plages/défauts alignés (tests de parité directs), empreintes
    golden 16×16, identité neutre, bornes et alpha ponctuel ;
  - panneau Effets : navigateur, recherche, contrôles, réinitialisation et tests UI verts.
- **Constat non livré / partiel / à documenter comme limites** :
  - **pile d'effets non destructive non intégrée** : pas d'instance/pile dans le document, pas
    de commande session/FFI, pas de sérialisation `.imgn`, pas de cache/halo/tuilage, pas de
    rastérisation/presets ; le panneau n'applique pas réellement d'effet ;
  - **actions automatiques en cours d'intégration** : aucune UI/commande dans `a57ce0c`,
    modifications non committées en cours non validées ici ; `analyze_auto_enhance` retourne
    des paramètres sans application M5 ; `background_mask` n'est pas appliqué comme masque ;
  - **retouche** : réparation = 16 décalages fixes + anneau (pas PatchMatch, modes inertes),
    clone à décalage automatique sans source explicite (`aligned`/`sampleAll` inertes), profil
    radial avec `hardness` 0,5 + pression, estompe `finger` par mélange ;
  - **RTC-08/09** : trois implémentations divergentes (bilatéral 3×3, `denoise_grid` RVB,
    flou boîte M5 ; débanding boîte 5×5 + tramage TIN/uniforme), pas de `Qualité` rayon 2 ni
    de repli `IA locale` côté `auto_retouch`, pas de Sobel/TPDF conforme fiche ;
  - **effets** : divergences de formules listées dans `docs/M8.md` §4.5 et la fiche EFF ;
  - **performance** : `effet/bokeh` dépasse 2 s (≈ 2 029 ms, 4 mesures), `oil` à 15 % de marge,
    tampons pleins `f32` jusqu'à ≈ 829 Mio RSS, défauts seuls, hôte M4 uniquement, pas de
    `rayon`, pas de mesure Android ni de Lanczos-3/×1,5/×3/×4, brosses dodge/burn/sharpen/
    soften/saturate hors benchmark ;
  - **contrôles** : corrections récentes de recherche (accents/casse), de réinitialisation
    `effectMeta` et de filtre après application présentes dans l'arbre de travail non
    committé et couvertes par les 24 tests Flutter M8 ; les contrôles `aligned`, `sampleAll`,
    `mode` réparation restent sans effet moteur ; actions auto absentes de l'UI.
- **Écarts documentaires corrigés** : catégories d'effets = **9** (et non 8) dans la fiche EFF
  et le journal ; l'ADR-0033 (hors périmètre de modification de cet audit) indique encore
  « 8 catégories » ; critères d'acceptation des 6 fiches passés de « tout décoché » à cochés
  uniquement pour les points réellement vérifiés, avec reste explicite ; `PARITY.md`,
  `FEATURES.md` et `README.md` alignés sur l'état partiel (aucune nouvelle fonction M8
  comptée comme validée à parité).


## 8. Second audit d'état après fusion dans `main` — base `bc51d9a` (2026-12-16)

- **Périmètre** : documentation seulement (aucun code/test modifié). Commits fusionnés :
  `a2d9b3e` (actions automatiques, réglages et moteur d'effets linéaire), `fb0f26a` (pile
  d'effets non destructive Rust), `bc51d9a` (pile d'effets Dart/MockSession/UI). Le §7
  ci-dessus conserve l'état antérieur à la fusion comme historique.
- **Tests exécutés sur `bc51d9a`** :
  - `cargo test --workspace` : **697 réussis**, 0 échec ;
  - tests Rust dédiés M8 : **124 verts** — `pixelity-core` : `m8_effects` 36, `m8_effects_stack`
    4, `m8_adjustments` 10, `m8_retouch` 26, `m8_auto_retouch` 16, `m8_catalog_parity` 5
    (97) ; `pixelity-app` : `m8_auto_actions` 9, `m8_effects_stack` 6, `m8_retouch` 4 (19) ;
    `pixelity-io/m8_effects` 3 ; `pixelity-render-cpu/m8_effects` 3 ; `pixelity-ffi` 2 tests M8
    (sur 50 tests lib) ;
  - Flutter : `flutter test` **247 réussis, 6 captures ignorées** (dont 39 tests M8 :
    `m8_effects_stack_test.dart` 9, `m8_auto_actions_test.dart` 6, `m8_effects_panel_test.dart`
    10, `m8_retouch_test.dart` 9, `m8_retouch_tools_test.dart` 2,
    `m8_catalog_parity_test.dart` 3) ; `flutter analyze` : aucun problème.
  - Benchmark `docs/benchmarks/M8-cpu.md` du 2026-12-16 (non relancé pendant l'audit) :
    effets remesurés à 5 passes (`gaussian` 375,8 ms, `bokeh` **959,5 ms**, `twirl` 104,7 ms,
    `oil` **324,3 ms**) ; campagne complète retouche/auto : `retouche/repair` **3 591 ms >
    2 000 ms** (instantané pendant la réécriture de `retouch.rs`, à confirmer), clone 26,8,
    smudge 19,1, warp 59,4 ms ; `denoise_grid` 437,3, `deband_grid` 204,9,
    `background_mask` 472,3, `upscale_nearest` 127,6, `upscale_bilinear` 902,3 ms.
- **Vérifié comme livré/intégré** :
  - moteur d'effets 31 effets en linéaire prémultiplié, formules alignées, API tuilée avec
    halo (`effect_halo`, `apply_effect_tile`, `apply_effect_tiled`) testée sur les 31 effets
    (≤ 1 niveau), optimisations bokeh (lignes balayées) et huile (sommes glissantes) ;
  - pile d'effets non destructive : `EffectInstance` sur calque, prépass avant opacité/masque/
    transformation/fusion, commandes session `AddEffect`/`RemoveEffect`/`ToggleEffect`/
    `MoveEffect`/`RasterizeEffects`, contrôles `effect:<instance_id>`, historique/undo/redo et
    coalescence, duplication/suppression, rastérisation raster réversible, `.imgn` (champ
    optionnel rétrocompatible) et WAL, FFI + Dart + MockSession + panneau Effets (pile visible,
    activation/réordonnancement/suppression/rastérisation, effet inconnu signalé, presets
    EFF-10 propres mono-effet dans le détail), cache d'assets renderer par pile+contrôles+
    contenu/styles et tests renderer/cache/multi-tuiles ;
  - actions automatiques AIM-01/02/03/05 intégrées session (`AutoEnhance`, `RemoveBackground`,
    `AutoCrop`, `SuperResolution`), FFI/Dart/UI (`AutoActionsPanel` via menu Plus) :
    AIM-03 réglages M5 non destructifs une entrée ; AIM-02 masque doux annulable avec refus
    verrouillé/non raster et `sample_all` ; AIM-05 crop affine non destructif composé ;
    AIM-01 agrandissement document/calques raster/masques/sélection/vecteurs/textes/styles/
    crop, garde 100 MP, serveur refusé, undo/redo exacts ;
  - réglages M5 réécrits : `denoise` bilatéral linéaire Rapide 3×3 / Qualité+IA locale 5×5 ;
    `deband` Sobel + lissage 3×3 + TPDF splitmix64 par canal sur coordonnées globales ;
    `superResolution` local non neutre (prétraitement en place + délégation Lanczos-3 via
    `apply_super_resolution`) ; contrat `tile_halo()`/`apply_buffer_at(origin)` exposé et testé
    manuellement (10 tests `m8_adjustments`) ;
  - retouche cœur : PatchMatch 7×7/5 itérations/modes `Objet`/`Réparation`/`Correcteur`/garde
    16 MP, `CloneSource::{Delta,Point}`, `with_clone_source`/`with_sample_source`, sémantique
    `aligned` et `sample_all` (26 tests cœur) ; 9 outils session/UI avec historique/undo/
    verrouillage.
- **Limites restantes explicites (non livré ou non vérifié)** :
  - **halo non branché dans `render.rs`** : `NodeKind::Adjustment` appelle toujours
    `op.apply_buffer(..., TILE_SIZE, TILE_SIZE)` sur la tuile locale, sans tampon étendu
    `tile_halo()` ni `apply_buffer_at`/origine document ; coutures et TPDF local possibles pour
    les calques de réglage spatiaux en multi-tuiles, aucun test renderer pour ces cas ;
  - **retouche avancée non transmise depuis `session.rs`** : `RetouchStroke::new(...)` sans
    `.with_clone_source(...)` ni `.with_sample_source(...)`, nouvelle instance par geste ⇒
    source explicite, `aligned` inter-gestes et `sampleAll` inactifs depuis UI/FFI ; pas de
    choix de source UI ; `repair_mode` transmis ;
  - **performance** : `retouche/repair` 3 591 ms > 2 s dans la campagne complète (à
    confirmer/optimiser) ; brosses dodge/burn/sharpen/soften/saturate absentes du benchmark ;
    rayons extrêmes, piles longues, Lanczos-3/×1,5/×3/×4, mode `Tourner`, preview 30 fps non
    mesurés ; hôte M4 mono-thread uniquement, aucun Android, pas de `--bench` CI ;
  - **mémoire/rendu effets** : prépass plein buffer `apply_effect_stack` par calque dans le
    renderer/`render.rs` (l'API `apply_effect_tiled` n'y est pas branchée) ; RSS ≈ 646 Mio
    `gaussian`, ≈ 463 Mio `bokeh`/`twirl`/`oil`, 692 Mio `deband_grid` ; remappings globaux
    `tile`/`kaleidoscope`/`offset` sans halo fini ;
  - **effets** : `RasterizeEffects` n'agit que sur les calques raster ; presets EFF-10
    mono-effet appliqués au brouillon (pas multi-effets ni entrée « Preset — <nom> ») ;
    `displace` sans carte de déplacement ; EFF-09 inchangé (outils existants) ; pas de goldens
    PNG ni validation perceptuelle SSIM/ΔE00 ;
  - **auto/réglages** : `face` ignoré, moteur serveur refusé, qualité classique sans ML ;
    super-résolution en grille dense (pic mémoire potentiel ×4, garde 100 MP), pas de mesure
    12 MP du Lanczos-3 ni de la détection/analyse ; `background_mask`/`denoise_grid`/
    `deband_grid` du benchmark restent les fonctions pures/legacy (les opérateurs M5 réécrits
    ne sont pas mesurés en 12 MP) ; pas de matting cheveux ; pas de TalkBack/Android ;
  - **profil radial retouche** : `falloff(hardness)` (défaut session 0,5) + pression, toujours
    différent du profil doux fixe de la fiche ; ADR-0033 indique encore « 8 catégories » (9
    réelles) ; `M8-cpu.md` garde une note obsolète sur `upscale_grid` sans Lanczos.
- **Docs mises à jour par ce second audit** : `docs/M8.md` (réécrit), ce journal (§8),
  les 6 fiches `docs/analysis/specs/M8/*`, `docs/PARITY.md`, `docs/FEATURES.md` (M8),
  `README.md` (M8), `docs/benchmarks/M8-cpu.md` (corrections de notes ciblées).
