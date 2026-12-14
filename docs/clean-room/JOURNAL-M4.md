# Journal de preuves clean-room — M4 « Outils de base »

- **Date** : 2026-12-14
- **Jalon** : M4
- **Périmètre** : sélections géométriques et par couleur, modification de sélection,
  pinceau, gomme, recadrage/redressement, transformation libre des calques, barre contextuelle,
  gestes tactiles et stylet.
- **Protocole applicable** : [`PROTOCOL.md`](PROTOCOL.md) (clean-room documentaire, sources
  publiques uniquement, aucune extraction de binaire ni d'asset).

## 1. Méthode et limites

Ce jalon poursuit la clean-room documentaire du projet : l'analyse s'appuie sur la
documentation publique générale du guide utilisateur (version 5.0, pages désignées par leur
slug `G:<slug>` et datées du 2026-12-14) et sur le catalogue UI interne déjà créé par nos soins
(`ui/lib/domain/catalog.dart`).

Aucune capture d'écran de l'application de référence n'a été ouverte pour M4, aucune
observation directe `O` n'a été ajoutée au-delà du besoin fonctionnel déjà consigné dans
`docs/FEATURES.md` (PLT-03), et aucun fichier de `reference/` n'a été lu ou requis. Les pages
publiques ont été consultées pour comprendre l'intention et les paramètres généraux ; les
comportements précis retenus sont reformulés dans les fiches et les algorithmes sont définis
par nous.

## 2. Sources publiques consultées (reformulées)

| Réf | Slug / origine | Consulté le | Observation générale retenue | Fiches liées |
|---|---|---|---|---|
| SRC-M4-01 | G:geometric-selections | 2026-12-14 | Sélections rectangulaire et elliptique, modes de combinaison, contour progressif, lissage des bords. | SEL-01/02 |
| SRC-M4-02 | G:select-by-drawing | 2026-12-14 | Lasso libre et lasso polygonal, fermeture du contour par dessin. | SEL-01/02 |
| SRC-M4-03 | G:selections-intro | 2026-12-14 | Sélection par similarité de couleur, tolérance, contiguïté, échantillonnage des calques. | SEL-03/04 |
| SRC-M4-04 | G:modify-selections | 2026-12-14 | Modification de sélection : inversion, contour progressif, dilatation/contraction, lissage. | SEL-07 |
| SRC-M4-05 | G:selection-to-mask | 2026-12-14 | Conversion d'une sélection en masque de calque. | SEL-07, ADR-0019 |
| SRC-M4-06 | G:bitmap-mask | 2026-12-14 | Masque bitmap de calque, convention blanc = visible. | ADR-0019 |
| SRC-M4-07 | G:brushes | 2026-12-14 | Pinceau et gomme : taille, dureté, opacité, flux, mode de fusion, réponse à la pression et à l'inclinaison, restauration de pixels pour la gomme. | PNT-01/02 |
| SRC-M4-08 | G:brush-settings | 2026-12-14 | Réglages de pinceau et espacement des touches. | PNT-01 |
| SRC-M4-09 | G:manage-brushes | 2026-12-14 | Bibliothèque et organisation des pinceaux (presets propres en M4). | PNT-01 |
| SRC-M4-10 | G:crop-straighten | 2026-12-14 | Recadrage avec proportions, redressement angulaire, grille de composition, option d'effacement hors zone. | CRV-01 |
| SRC-M4-11 | G:transform | 2026-12-14 | Transformation libre d'un calque (déplacement, échelle, rotation, miroir) avec interpolation. | CRV-07/LYR-16 |
| SRC-M4-12 | G:resize-rotate-flip | 2026-12-14 | Redimensionner, tourner, retourner un calque ou une image. | CRV-07/LYR-16 |
| SRC-M4-13 | G:tools | 2026-12-14 | Outils et options contextuelles associées. | UI-03 |
| SRC-M4-14 | G:toolbar | 2026-12-14 | Barre d'outils contextuelle dépendant de l'outil actif. | UI-03 |
| SRC-M4-15 | `docs/FEATURES.md` PLT-03 (source O, besoin fonctionnel) | 2026-12-14 | Stylet Android : pression, inclinaison, latence (S-Pen, USI). Aucune capture propriétaire réutilisée. | UI-03/PLT-03 |
| SRC-M4-16 | `ui/lib/domain/catalog.dart` (catalogue interne) | 2026-12-14 | Libellés, plages, défauts et pas des contrôles UI M4. | Toutes |

Les URL du guide suivent la base et les identifiants de l'annexe de `docs/FEATURES.md` ; les
liens sont reportés dans la table `Sources` de chaque fiche. Aucune citation de texte de
documentation n'est reproduite au-delà d'une reformulation courte.

## 3. Ce qui est défini par nous

Les éléments suivants ne sont pas attribués à la documentation publique : ils sont conçus
pour notre architecture et nos contraintes Android, et testables sur nos propres goldens.

### Sélections et masques

- Représentation de la sélection active par un `TileGrid` creux de même taille que le document,
  couverture 8 bits dans le canal rouge, `g = b = v`, `a = 255` si `v > 0`, tuile absente = 0 ;
  masques de calque dans le même format, lus sur le canal rouge.
- Rastérisation déterministe : rectangle entier aligné pixel-exact, ellipse en
  sous-échantillonnage 4×4 (ou test du centre sans anticrénelage), lasso/polygone remplis par
  balayage pair-impair (quatre sous-lignes verticales et recouvrement horizontal exact avec
  anticrénelage), lissage du lasso par passes de Chaikin fermées (`ceil(smooth / 2)`).
- Formules de combinaison Nouveau (`m`) / Ajouter (`max`) / Soustraire
  (`round(v × (1 − m/255))`) / Intersection (`min`), inversion `255 − v`, contour progressif
  gaussien séparable (`σ = feather / 2`, rayon `ceil(3σ)`, zéro hors document),
  dilatation/contraction sur disque exact avec voisins hors document neutres (0 en dilatation,
  255 en contraction), résumé bornes + couverture.
- Distance colorimétrique normalisée sur RGBA8 sRGB direct
  (`100 × sqrt(Δr² + Δg² + Δb² + Δa²) / 510`) pour la baguette et la plage de couleurs,
  remplissage 4-connexe, formule d'adoucissement linéaire de la plage de couleurs.
- Sélection active stockée dans `SessionState` et `HistoryState` (chaque commande de sélection
  est une entrée réversible), conversion en masque réversible ; overlay Flutter par cadre
  englobant ; nouveau masque réellement blanc opaque ; suppression d'un calque libérant ses
  entrées de `ContentMap` ; duplication avec contenu et masque.

### Peinture

- `PointerSample { x, y, pressure, tilt_x, tilt_y }`, stabilisation exponentielle
  `α = clamp(1 − 0,95 × smoothing, 0,05, 1)` (1 si nulle), espacement `spacing × size`
  (défauts moteur `spacing = 0,08`, `tilt_sensitivity = 0,5` définis par nous), pression
  normalisée `[0,05 ; 1]` module rayon et intensité, inclinaison en ellipse orientée de
  demi-grand axe `R × e` et demi-petit axe `R` (`e = 1 + 1,5 × tilt_sensitivity × t`), profil
  radial `smoothstep` entre dureté et bord.
- Modèle à base immuable + grille accumulée creuse par trait (source-over des touches
  `a_new = a + inc × (1 − a)`, alpha final `accum × opacity`), gomme par réduction d'alpha
  (`a' = round(a × (1 − e))`), clipping par la couverture de sélection, une seule entrée
  d'historique par geste via `begin_gesture`/`update_gesture`/`end_gesture`, zones sales
  bornées aux touches ; défauts propres à la gomme (`smoothing = 0,1`,
  `tilt_sensitivity = 0`).
- Défauts moteur complémentaires et mode `Traversant` ramené à `Normal` pour un pinceau ;
  bascule « Restaurer les pixels » conservée sans effet propre en M4.

### Recadrage et transformations

- `CropSpec { x, y, width, height, angle_degrees }` et transformation sortie → source
  `T(centre) · R(angle) · T(−width/2, −height/2)` ; dimensions ramenées à au moins 1 et
  fenêtre bornée au document source (`clamped`) ; composition des recadrages par affines ;
  échantillonnage bilinéaire en linéaire prémultiplié avec chemin exact pour `angle = 0` et
  coordonnées entières ; recadrage non destructif stocké dans l'état et l'historique ;
  effacement logique hors cadre sans suppression physique en M4.
- `Layer.transform: Affine` pour translation, échelle, rotation et miroir ; commandes
  réversibles (`setLayerTransform`, `translateLayer`, `flipLayer(id, horizontal)`,
  `rotateLayer(id, degrees)`, `resetLayerTransform`) ; échantillonnage bilinéaire linéaire
  prémultiplié et masque solidaire ; chemin exact conservé pour l'identité et la translation
  entière afin de ne pas modifier les goldens M3 ; pivot par défaut au centre du calque ; une
  matrice singulière retombe sur l'identité au rendu.
- Bornes d'interface : cibles ≥ 48 dp, un doigt/stylet outil, deux doigts pan/zoom avec
  annulation du geste outil en cours, aperçu local des sélections, du recadrage et des
  poignées, curseur pinceau local ; `API_VERSION` 0.4.1 et snapshot enrichi.

## 4. Ce qui n'a pas été fait (garanties clean-room)

- [x] Aucune décompilation, désassemblage, inspection de binaire ou dump mémoire.
- [x] Aucune extraction d'icône, illustration, police, son, template, preset ou autre ressource.
- [x] Aucune rétro-ingénierie du format `.pxd` ou d'un format non documenté.
- [x] Aucune copie de code ou de nom d'API interne de l'application de référence.
- [x] Aucune reproduction de texte de documentation au-delà d'une reformulation courte.
- [x] Aucune capture ni asset extrait n'est ajouté au dépôt ; aucun fichier de `reference/`
      n'est requis par le code, les tests ou la documentation M4.
- [x] Aucun vocabulaire de marque dans les libellés d'interface : les libellés utilisés
      proviennent du catalogue propre (`Rectangle de sélection`, `Ellipse de sélection`,
      `Lasso`, `Lasso polygonal`, `Baguette magique`, `Sélection par couleur`, `Pinceau`,
      `Gomme`, `Recadrage`, `Disposition`, `Contour progressif`, `Lisser les bords`,
      `Restaurer les pixels`, `Proportions`, `Redressement`, `Grille`…).
- [x] Livrables documentaires M4 limités à de nouveaux fichiers ; aucun fichier existant n'a
      été modifié par ce lot, notamment `docs/PARITY.md`, laissé au responsable d'intégration.
- [x] Aucun marqueur de tâche en attente ni écart implicite : les différences assumées sont
      explicitées dans chaque fiche et dans les ADR-0019, ADR-0020 et ADR-0021.

## 5. Livrables documentaires M4

| Livrable | Chemin | Statut |
|---|---|---|
| Spécifications | [`SEL-01/02`](../analysis/specs/M4/SEL-01-02-selections-geometriques.md), [`SEL-03/04`](../analysis/specs/M4/SEL-03-04-baguette-plage.md), [`SEL-07`](../analysis/specs/M4/SEL-07-modifier-selection.md), [`PNT-01`](../analysis/specs/M4/PNT-01-pinceau.md), [`PNT-02`](../analysis/specs/M4/PNT-02-gomme.md), [`CRV-01`](../analysis/specs/M4/CRV-01-recadrage-redressement.md), [`CRV-07/LYR-16`](../analysis/specs/M4/CRV-07-LYR-16-transformation-libre.md), [`UI-03/PLT-03`](../analysis/specs/M4/UI-03-PLT-03-gestes-stylet.md) | spécifié |
| ADR | [`0019`](../adr/0019-selections-masques-tuiles.md), [`0020`](../adr/0020-moteur-pinceau-transactions.md), [`0021`](../adr/0021-recadrage-vue-et-transformations.md) | accepté |
| Journal | ce document | rédigé le 2026-12-14 |

## 6. Vérification documentaire

| Date | Contrôle | Résultat |
|---|---|---|
| 2026-12-14 | Sources datées et slugs `G:` cohérents avec `docs/FEATURES.md` | conforme |
| 2026-12-14 | Paramètres UI alignés sur `ui/lib/domain/catalog.dart` (plages, défauts, pas, libellés) | conforme |
| 2026-12-14 | Liens relatifs entre fiches, ADR et journal | vérifiés |
| 2026-12-14 | Absence de vocabulaire de marque dans les libellés UI et absence de marqueur de tâche en attente | conforme |
| 2026-12-14 | Aucun fichier existant modifié par ce lot documentaire ; `docs/PARITY.md` intact | conforme |
