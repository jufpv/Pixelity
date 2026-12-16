# EFF-01 à EFF-11 — Effets non destructifs et pile d'effets

- Statut : spécifié — moteur pur livré et testé, pile non destructive non intégrée, formules divergentes (audit 2026-12-16)
- Domaine : effets
- Cible : V1 (EFF-01, EFF-03, EFF-09, EFF-11) / V2 (EFF-02, EFF-04 à EFF-08, EFF-10)
- Jalon : M8

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:blur — https://support.apple.com/guide/pixelmator-pro/pix29c8be33c/mac | 2026-12-15 | Guide v5.0 : catégorie flous (gaussien, mouvement, radial, zoom, bokeh, objectif), réglages de rayon, angle, distance, diaphragme, qualité (reformulé). |
| SRC-02 | G:distortion — https://support.apple.com/guide/pixelmator-pro/pixrw43z36ln/mac | 2026-12-15 | Guide v5.0 : distorsions (bosselage, contraction/expansion, tourbillon, verre, ondulation, déplacement) par déformation de l'image (reformulé). |
| SRC-03 | G:sharpen-effect — https://support.apple.com/guide/pixelmator-pro/pix6g0vn51xp/mac | 2026-12-15 | Guide v5.0 : effets de netteté : masque de netteté et accentuation des bords (reformulé). |
| SRC-04 | G:effect-categories — https://support.apple.com/guide/pixelmator-pro/pix502jmg4lg/mac | 2026-12-15 | Guide v5.0 : catégories d'effets (couleur, tuilage, stylisation, demi-teintes, générateurs) et paramètres associés (reformulé). |
| SRC-05 | G:effects — https://support.apple.com/guide/pixelmator-pro/pix6zmny4xl5/mac | 2026-12-15 | Guide v5.0 : application d'effets non destructifs et empilement/combinaison d'effets sur un calque (reformulé). |
| SRC-06 | G:fill — https://support.apple.com/guide/pixelmator-pro/pix38ba7f0c9/mac | 2026-12-15 | Guide v5.0 : remplissage par couleur, dégradé ou motif (reformulé). |
| SRC-07 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-15 | **31 descripteurs d'effets** répartis en 9 catégories (Flou (`gaussian`, `motion`, `radial`, `zoom`, `bokeh`, `lens`), Distorsion (`bump`, `pinch`, `twirl`, `glass`, `ripple`, `displace`), Netteté (`unsharp`, `edges`), Couleur (`vintage`, `crossProcess`, `bleach`, `sepia`), Tuilage (`tile`, `kaleidoscope`, `offset`), Stylisation (`posterize`, `comic`, `oil`, `crystallize`), Demi-teintes (`halftoneDots`, `halftoneLines`), Générateurs (`clouds`, `noise`), Autres (`vignette`, `glow`). Contrôles, plages et défauts exacts détaillés ci-dessous. Le catalogue expose aussi les réglages `denoise`, `deband`, `sharpen`, `colorMatch`, `superResolution` (traités dans les fiches RTC/AIM M8) et l'outil `fill`/`gradient` (M4/PNT-05). |
| SRC-08 | `docs/FEATURES.md` §6 (EFF-01 à EFF-11), `docs/PLAN.md` §5 (M8), `docs/ARCHITECTURE.md` §3.1, §3.2, §7.3 | 2026-12-15 | Effets et empilement non destructif : propriétés/calques, jamais pixels écrasés sans rastérisation explicite ; rendu CPU déterministe (vérité), tuiles 256², cache par révision, pipeline linéaire prémultiplié, alpha préservé. |
| SRC-09 | `core/imagin-core/src/effects.rs`, `core/imagin-core/src/lib.rs`, ADR-0033, ADR-0023, ADR-0029 | 2026-12-15 | Socle pur `imagin-core::effects` prévu M8 (en cours) ; ADR-0033 : effets classiques déterministes CPU dans le cœur + assets par tuiles, sans ML ; ADR-0023 (pipeline des réglages non destructifs) et ADR-0029 (caches d'assets par révision) fournissent le modèle d'intégration. |
| SRC-10 | Concepts publics : flou gaussien séparable, flou de mouvement/radial/zoom par agrégation d'échantillons, noyau bokeh polygonal, champ de déplacement inverse, bruit de valeur/fBm, tramage ordonné/demi-teintes, postérisation, filtres Kuwahara/Voronoi, TPDF | 2026-12-15 | Concepts classiques publics de traitement d'image ; toutes les formules, normalisations, bornes et paramètres internes sont définis par nous, aucune implémentation ni preset tiers copié. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Appliquer des transformations visuelles (flous, distorsions, netteté, couleur, tuilage,
stylisation, demi-teintes, générateurs, vignettage, lueur) sans détruire l'image originale,
les combiner en pile ordonnée et réglable, et obtenir un rendu identique en aperçu et à
l'export.

## Comportement attendu

- Entrées : contenu du calque (raster, vectoriel ou texte rastérisé, ou groupe selon la pile),
  liste ordonnée d'instances d'effets `EffectInstance { id, effectId, controls, enabled }`
  attachée au calque ou portée par un calque d'effet/réglage ; éventuelle opacité/masque de
  calque ; paramètres résolus depuis le catalogue (défauts, bornes, choix).
- Sorties : contenu transformé en espace de travail linéaire prémultiplié `f32`, alpha préservé
  (sauf générateurs qui produisent un contenu opaque sur leur empreinte), quantification RGBA8
  sRGB déterministe pour l'affichage/export. Aucune écriture dans les tuiles sources.
- Non destructif : oui — les effets sont des données (identifiant + contrôles) dans l'état du
  document et sérialisées dans `.imgn` ; activer/désactiver, réordonner, modifier un contrôle,
  supprimer un effet sont des commandes réversibles (snapshot COW, une entrée d'historique par
  action de l'utilisateur, coalescence des glissements de curseur) ; « rastériser les effets »
  est une action explicite distincte qui aplatit le contenu dans les tuiles (également
  annulable).
- Interaction avec : ordre des calques/groupes, masques et opacité de calque, modes de fusion
  (l'effet s'applique au contenu du calque avant son opacité/masque/fusion), réglages de
  calque (ordre de la pile : les effets d'un calque s'appliquent à son contenu puis les
  réglages/effets parents), historique (undo/redo exact), preview/final (mêmes opérateurs et
  formules ; preview limité au viewport/tuiles visibles), cache d'assets par révision,
  `displace` (carte fournie par l'utilisateur ou calque de carte), `clouds`/`noise` (graines
  explicites/constantes déterministes).

## Paramètres — catalogue des 31 effets

Les plages, défauts et choix ci-dessous reprennent exactement `ui/lib/domain/catalog.dart`
(alignement vérifié par test de parité). Les formules sont définies par nous.

### Flous (EFF-01)

| `id` | Contrôles (plage, défaut) | Définition déterministe (linéaire prémultiplié) |
|---|---|---|
| `gaussian` | `radius` 0..200 px (12) ; `quality` `Brouillon`/`Normale`/`Haute` | Flou gaussien séparable, `σ = radius/2` (si `radius = 0` → identité) ; `Brouillon` = 2 passes de boîte approchant la gaussienne (O(1)/pixel), `Normale` = noyau gaussien séparable tronqué à `⌈3σ⌉` normalisé, `Haute` = même noyau tronqué à `⌈4σ⌉` en `f32` avec poids précalculés par ligne/colonne ; bords clamp ; alpha flouté en prémultiplié. |
| `motion` | `angle` −180..180° (0) ; `distance` 0..200 px (20) | Moyenne de `N = min(64, max(1, ceil(distance)))` échantillons bilinéaires le long du segment centré de direction `(cos angle, sin angle)` et de longueur `distance` ; `distance = 0` → identité ; accumulation en prémultiplié. |
| `radial` | `centerX`, `centerY` 0..1 (0,5) ; `amount` 0..100 (18) | Flou radial : pour chaque pixel, `N = 16` échantillons répartis entre le pixel et sa projection radiale vers l'extérieur (facteur `1 + amount/100 · t`), centré sur `(centerX·w, centerY·h)` ; moyenne pondérée uniforme ; coaxial au centre → identité locale. |
| `zoom` | `centerX`, `centerY` 0..1 (0,5) ; `amount` 0..100 (22) | Flou de zoom : `N = 16` échantillons bilinéaires le long du rayon depuis le centre `(centerX·w, centerY·h)` avec facteur d'échelle `1 − amount/100 · t` (échantillonnage vers le centre) ; moyenne uniforme ; prémultiplié. |
| `bokeh` | `radius` 0..100 px (14) ; `blades` 3..12 (6) ; `rotation` 0..360° (0) | Noyau uniforme sur un polygone régulier convexe à `blades` côtés, rayon `radius`, orienté par `rotation`, centré ; poids 1 à l'intérieur (anti-aliasé par couverture de bord déterministe) et 0 dehors ; normalisation par somme des poids ; convolution par agrégation d'échantillons dans la boîte englobante bornée (ou noyau précalculé). |
| `lens` | `radius` 0..80 px (10) ; `highlights` 1..4 (2) | Flou gaussien de rayon `radius` (`σ = radius/2`) avec pondération des hautes lumières : les échantillons dont la luminance dépasse un seuil (0,7) sont multipliés par `highlights` avant flou puis le résultat est recombiné avec la version non boostée (approximation de halo d'objectif, définie par nous) ; alpha prémultiplié. |

### Distorsions (EFF-02)

Toutes les distorsions sont des **mappings inverses** : pour chaque pixel destination `q`, on
calcule un point source `p = q + déplacement(q)` (ou transformation inverse), puis on
échantillonne bilinéairement le tampon source (prémultiplié, hors bornes = transparent/clamp
selon le cas) dans le même repère document. Le centre normalisé est `(cx·w, cy·h)`.

| `id` | Contrôles (plage, défaut) | Définition déterministe |
|---|---|---|
| `bump` | `amount` 0..100 (30) ; `scale` 1..100 (24) | Bosselage : déplacement radial sinusoidal localisé par grille de largeur `scale` px : `r = q − centre`, `φ = 2π·r/scale`, `δ = (amount/100)·scale·0,15·(sin φ_x, sin φ_y)` ; source `p = q + δ` (effet loupe/bosse par fronts périodiques ; phase fixée à 0 par rapport au coin document pour le déterminisme). |
| `pinch` | `amount` −1..1 (0,3) ; `centerX`, `centerY` 0..1 (0,5) | Contraction/expansion : pour `p = q − c`, rayon normalisé `ρ = ‖p‖ / (0,5·min(w,h))` borné à `[0,1]`, facteur `k = 1 + amount·(1 − smoothstep(0,1,ρ))` ; source `p_src = c + p / max(k, 0,05)` ; `amount > 0` contracte, `amount < 0` expanse. |
| `twirl` | `angle` −720..720° (180) ; `radius` 10..100 (45) | Tourbillon : `R = radius` px, `t = 1 − smoothstep(0,1, ‖q−c‖/R)`, rotation inverse d'angle `−angle·t` autour du centre ; source = centre + `R(−angle·t)·(q−centre)` ; hors rayon identité. |
| `glass` | `scale` 1..100 (18) ; `refraction` 0..5 (1,4) | Verre : champ de déplacement dérivé d'un bruit de valeur lisse déterministe à deux canaux (hachage entier des coins de cellule `(floor(x/scale), floor(y/scale))`, interpolation smoothstep, valeurs dans `[-1,1]`) ; `δ = refraction·scale·0,25·(n_x, n_y)` ; source `p = q + δ` ; aucun RNG global. |
| `ripple` | `amplitude` 0..100 (12) ; `wavelength` 2..200 (40) ; `phase` 0..360° (0) | Ondulation : `δ_y = (amplitude/25)·sin(2π·q_x / wavelength + phase)` (ondes verticales, orientation fixée par nous), `δ_x = 0` ; source `p = (q_x, q_y + δ_y)`. |
| `displace` | `map` action (carte de déplacement) ; `scale` 0..200 (32) | Déplacement par carte : si aucune carte n'est fournie → **identité documentée** (aucune erreur) ; sinon la carte (image/layer RGBA8) est lue en coordonnées document (bilinéaire, clamp/bords répétés), `dx = (R/255 − 0,5)·2`, `dy = (G/255 − 0,5)·2`, `scale` en px ; source `p = q + scale·(dx, dy)` ; une carte 1×1 ou monochrome n'a pas d'effet (δ=0). |

### Netteté (EFF-03)

| `id` | Contrôles (plage, défaut) | Définition déterministe |
|---|---|---|
| `unsharp` | `amount` 0..3 (0,6) ; `radius` 0,2..40 px (2) | Masque flou sur luminance linéaire : `G = gaussien(Y, σ = radius)` (séparable, tronqué 3σ), `D = Y − G` ; sur-échantillon borné par min/max locaux 3×3 ; `Y' = clamp(Y + amount·D, 0,1)`, canaux remis à l'échelle `Y'/Y` (si `Y ≤ ε`, ajout scalaire borné) ; alpha inchangé. |
| `edges` | `amount` 0..100 % (25) | Accentuation des bords : magnitude de Sobel sur luminance linéaire `e = sqrt(Gx² + Gy²)/4` ; ajout `Y' = clamp(Y + (amount/100)·k_e·e, 0,1)` avec `k_e = 1,5` (renforce les contours de façon additive prudentée) ou variante multipliant les contours sombres selon la luminance ; canaux remis à l'échelle de luminance ; alpha inchangé. |

### Couleur (EFF-04)

| `id` | Contrôles (plage, défaut) | Définition déterministe |
|---|---|---|
| `vintage` | `fade` 0..1 (0,3) ; `grain` 0..1 (0,2) ; `tint` couleur 0xFFB98A5A | Délavage : contraste réduit autour de 0,5 et noirs relevés — `x₁ = (x − 0,5)·(1 − 0,3·fade) + 0,5`, puis `x₁ = x₁·(1 − 0,15·fade) + 0,08·fade` ; virage par mélange vers la teinte `tint` (convertie en linéaire) `x₂ = lerp(x₁, x₁·tint / max(Y_tint, ε), 0,35)` ; grain : bruit de luminance déterministe haché par coordonnées, amplitude `grain·0,04`, centré, ajouté à chaque canal (ou luminance) avant bornage ; alpha inchangé. |
| `crossProcess` | `strength` 0..1 (0,7) | Traitement croisé : courbes par canal en sRGB encodé (S-curve décalée : rouge contraste et gamma `γ_R = 1/(1+0,3·s)`, vert léger, bleu contraste haut `γ_B = 1/(1−0,25·s)`), mélange `lerp(x, x_cross, strength)` en linéaire après conversion ; bornage, alpha inchangé. |
| `bleach` | `strength` 0..1 (0,5) ; `preserveColor` bascule | Passage au blanc : luminance `Y`, désaturation `x₁ = lerp(x, Y, strength·0,8)` ; contraste renforcé autour de `0,5` en sRGB (`x₂ = 0,5 + (x₁−0,5)·(1 + 0,4·strength)`) ; si `preserveColor = 1`, mélanger le résultat désaturé avec la version non désaturée à `strength·0,5` pour garder une part de couleur ; alpha inchangé. |
| `sepia` | `intensity` 0..1 (0,8) | Sépia : `Y = 0,2126R + 0,7152G + 0,0722B` linéaire ; couleur sépia `S = Y · (1,07, 0,74, 0,43)` (teinte définie par nous) ; `x' = lerp(x, S, intensity)` borné ; alpha inchangé. |

### Tuilage (EFF-05)

| `id` | Contrôles (plage, défaut) | Définition déterministe |
|---|---|---|
| `tile` | `tileSize` 8..400 px (96) ; `offset` 0..1 (0,5) ; `mirror` bascule (1) | Tuilage : la source est réduite/considérée comme pavé de `tileSize` px (échantillonnage de la source à `(X mod tileSize, Y mod tileSize)` mis à l'échelle d'un pavé/document) ; `offset` décale la grille de `offset·tileSize` ; `mirror = 1` replie alternativement les coordonnées (miroir aux frontières pour éviter les coutures) ; interpolation bilinéaire, bords transparents hors source. |
| `kaleidoscope` | `segments` 2..24 (6) ; `rotation` 0..360° (0) | Kaléidoscope : centré au centre du document ; coordonnées polaires `(r, θ)` ; angle replié dans un secteur de `2π/segments` avec symétrie miroir, `rotation` ajoutée à θ ; échantillonnage bilinéaire de la source au point reconstruit (borné au disque/document). |
| `offset` | `x` −1..1 (0,5) ; `y` −1..1 (0,5) | Décalage circulaire : translation de `(x·w, y·h)` avec enroulement modulo `(w, h)` ; échantillonnage bilinéaire prémultiplié (bords enroulés, pas de transparence). |

### Stylisation (EFF-06)

| `id` | Contrôles (plage, défaut) | Définition déterministe |
|---|---|---|
| `posterize` | `levels` 2..64 (8) | Postérisation : quantification uniforme par canal en sRGB encodé `q = floor(clamp(x,0,1)·(levels−1) + 0,5)/(levels−1)` (arrondi déterministe) ; retour linéaire ; alpha inchangé. |
| `comic` | `edges` 0..1 (0,5) ; `colors` 2..16 (6) | Bande dessinée : quantification couleur en `colors` niveaux (via luminance/OKLab simplifié : quantifier chaque canal selon `colors`, définir par nous : quantification par canal en sRGB sur `colors` niveaux) + contours noirs dérivés des gradients de Sobel (`e > seuil` où seuil dépend de `edges`, épaisseur 1 px, multiplicatif/écrasement vers noir) ; alpha inchangé. |
| `oil` | `radius` 1..20 (5) ; `sharpness` 0..1 (0,4) | Peinture à l'huile : filtre type Kuwahara par quadrants de rayon `radius` (moyenne et variance par quadrant, sélection du quadrant de variance minimale, fenêtre bornée (2r+1)²) ; `sharpness` mélange le résultat avec un renforcement local (unsharp léger) ; prémultiplié, alpha inchangé. |
| `crystallize` | `size` 2..200 px (24) | Cristallisation : cellules de Voronoï sur une grille de pas `size` px avec un point germe par cellule déterminé par hachage entier de la cellule (déterministe, sans RNG) ; pour chaque pixel, trouver le germe le plus proche parmi les 9 cellules voisines et prendre la couleur de la source à ce germe (échantillonnage au plus proche ou bilinéaire) ; alpha du germe. |

### Demi-teintes (EFF-07)

| `id` | Contrôles (plage, défaut) | Définition déterministe |
|---|---|---|
| `halftoneDots` | `dotSize` 2..60 px (10) ; `angle` 0..90° (45) ; `contrast` 0..2 (1) | Demi-teintes par points sur grille tournée d'angle `angle`, pas `dotSize` : luminance locale `Y` (linéaire ou sRGB selon définition : sRGB encodé) ajustée par `contrast` autour de 0,5 ; rayon du point `r = (dotSize/2)·sqrt(1 − Y_ajustée)` ; pixel = noir si distance au centre de cellule ≤ r, sinon blanc (ou deux couleurs noir/blanc) ; anti-alias par couverture sur le bord (option fixée : seuil dur avec suréchantillonnage 2×2 déterministe) ; alpha inchangé (ou conservé du pixel source). |
| `halftoneLines` | `spacing` 2..60 px (8) ; `angle` 0..180° (30) | Demi-teintes par lignes parallèles tournées d'angle `angle`, pas `spacing` : phase `u = projection sur la normale / spacing` ; largeur de trait modulée par la luminance `w = clamp(1 − Y_enc, 0, 1)` ; pixel noir si `frac(u)` dans la bande centrée de largeur `w`, sinon blanc ; seuil anti-aliasé (2×2 déterministe) ; alpha conservé. |

### Générateurs (EFF-08)

| `id` | Contrôles (plage, défaut) | Définition déterministe |
|---|---|---|
| `clouds` | `scale` 1..16 (4) ; `seed` 0..999 (42) ; `colorA`, `colorB` couleurs (0xFF2B3040, 0xFF7C5CFF) | Nuages : bruit fBm procédural déterministe (valeur lissée multi-octaves, 4 octaves, persistance 0,5, hachage entier des coins utilisant `seed`, échelle `scale` contrôlant la fréquence de base) ; valeur `t ∈ [0,1]` mappée par interpolation linéaire entre `colorA` et `colorB` en linéaire ; produit un champ opaque RGBA sur l'emprise (calque/zone) ; même `seed`/`scale` → même champ, aucun RNG global. |
| `noise` | `amount` 0..1 (0,25) ; `monochrome` bascule (1) ; `gaussian` bascule (0) | Bruit : pour chaque pixel, hachage entier déterministe (coordonnées + canal) ; si `gaussian = 0`, bruit uniforme `u ∈ [−1,1]` ; si `gaussian = 1`, somme de 12 uniformes centrée normalisée (approximation gaussienne déterministe, écart-type 1) ; amplitude `amount·0,2` (échelle définie par nous) ; `monochrome = 1` applique la même valeur aux trois canaux, sinon trois valeurs indépendantes ; ajout au tampon linéaire (ou sRGB défini : linéaire) borné `[0,1]`, alpha inchangé ; aucun seed dans le catalogue → graine fixe constante par instance (dérivée de l'identifiant d'instance/effet, stable entre sessions), pas d'horloge. |

### Autres (EFF-01..11)

| `id` | Contrôles (plage, défaut) | Définition déterministe |
|---|---|---|
| `vignette` | `amount` −1..1 (0,4) ; `radius` 0..1 (0,6) ; `softness` 0..1 (0,5) | Vignettage : distance normalisée au centre `r = ‖q−centre‖ / (0,5·diagonale·max(radius, ε))` ; facteur `f = 1 + amount·smoothstep(1−softness, 1+softness, r)` (borné `[0, max(0,1+amount)]`), multiplication des canaux linéaires par `f` (assombrissement si `amount > 0`, éclaircissement si < 0) ; alpha inchangé. |
| `glow` | `radius` 0..100 px (20) ; `intensity` 0..3 (0,8) | Lueur : extraire les hautes lumières `H = max(0, luminance − 0,6)` (par canal ou luminance, défini : luminance seuil) ; flou gaussien de `H` de rayon `radius` (`σ = radius/2`) ; ajouter en écran/additif `x' = clamp(x + intensity·G(H), 0,1)` ; alpha inchangé. |

### EFF-09 / EFF-10 / EFF-11 — Remplissages, presets et pile

- **EFF-09 Remplissages** : les remplissages couleur/dégradé/« motif » sont réalisés par les
  outils de remplissage/dégradé existants (PNT-05, M4) et/ou un calque de remplissage
  non destructif ; côté effets, aucun identifiant `fill` n'est ajouté au catalogue M8. Un
  remplissage est stocké comme contenu déclaratif (couleur unie, dégradé linéaire/radial/
  angulaire/réfléchi avec arrêts, ou motif = pavé déterministe généré par nos soins ou image
  fournie par l'utilisateur). Le motif par défaut n'est jamais extrait d'une application tierce.
- **EFF-10 Presets d'effets** : presets **définis par nous** (jeux de paramètres d'un ou
  plusieurs effets, par exemple « Flou doux », « Vieux papier », « Contraste noir et blanc »),
  stockés comme données déclaratives (identifiant stable, ordre d'effets, contrôles) ; appliquer
  un preset crée des instances d'effets modifiables (aucun écrasement) en une entrée
  d'historique « Preset — <nom> ». Aucun preset propriétaire n'est copié ou embarqué.
- **EFF-11 Empilement non destructif** : liste ordonnée d'instances d'effets par calque (et/ou
  calque d'effet dédié). Évaluation en composition :
  1. partir du contenu du calque (raster/vectoriel/texte rastérisé) en linéaire prémultiplié ;
  2. appliquer les effets actifs dans l'ordre de la pile (haut → bas ou bas → haut selon la
     convention de la pile, définie : l'ordre d'ajout est l'ordre d'application du premier au
     dernier, l'UI affichant la pile dans cet ordre) ; un effet désactivé est ignoré
     (identité exacte), un effet sans paramètre requis (ex. `displace` sans carte) est une
     identité documentée ;
  3. appliquer ensuite l'opacité, le masque, la transformation et le mode de fusion du calque
     par le compositeur existant (jamais dans l'effet).
  Les effets spatiaux sont évalués par tuile 256² avec un **halo** égal au rayon de support
  maximal de l'effet (rayon de flou `⌈3σ⌉`/`⌈4σ⌉`, rayon bokeh/glow, portée de déplacement,
  grain de cellule, etc.) ; le halo est étendu par lecture des tuiles voisines ou d'un tampon
  source, ce qui rend le rendu par tuiles identique au rendu plein buffer (aux arrondis près,
  golden multi-tuiles).
  Cache : les résultats d'effets sont mémorisés par révision/empreinte du calque et par
  paramètres résolus ; toute modification d'un contrôle, activation, réordonnancement ou
  modification du contenu invalide les seules tuiles touchées. Parallélisme `rayon`
  déterministe (collecte ordonnée par tuile). Aucun aléa non déterministe : les générateurs
  utilisent des hachages de coordonnées et des graines explicites (`clouds.seed`) ou fixes
  par instance (`noise`), jamais le temps.

## Cas limites

- Paramètres neutres quand ils existent : `gaussian.radius = 0`, `motion.distance = 0`,
  `pinch.amount = 0`, `twirl.angle = 0`, `ripple.amplitude = 0`, `unsharp.amount = 0`,
  `edges.amount = 0`, `bleach.strength = 0`, `sepia.intensity = 0`, `vignette.amount = 0`,
  `glow.intensity = 0` → identité exacte (goldens pixel-exacts, aucune allocation inutile).
- `displace` sans carte : identité documentée (pas d'erreur, pas de panique) ; carte de taille
  différente : rééchantillonnage bilinéaire clamp ; carte alpha 0 = déplacement nul.
- `clouds` / `noise` : `seed` hors plage borné ; `scale` proche de 0 borné ; mêmes graines →
  mêmes valeurs sur toutes les plateformes ; aucune dépendance à l'ordre des tuiles.
- Images 1×1, 1×N, N×1 : noyaux bornés au document (clamp), pas de division par zéro
  (`w`, `h`, `radius`, `scale` bornés par max(…, ε)) ; flous/radiaux sur centre dégénéré sans
  NaN.
- Pixels transparents/alpha partiel : convolution et distorsions en prémultiplié (pas de
  halo noir autour des bords transparents) ; les générateurs produisent un alpha opaque sur
  leur emprise ; `vignette` n'altère pas l'alpha ; `glow` sur zone transparente ne crée pas
  de couleur parasite (seuil luminance sur pixels d'alpha > 0).
- Très grands rayons (200 px) sur 12 MP : noyau précalculé / échantillonnage borné, tuiles
  avec halo ; budget mémoire maîtrisé ; temps ≤ 2 s pour les opérations ciblées sur appareil
  cible, preview par tuiles visibles.
- Pile longue (plusieurs effets) : composition séquentielle, coût additif ; chaque instance
  garde ses paramètres ; suppression/réordonnancement réversibles ; aucune mutation des
  tuiles sources tant que « rastériser » n'est pas demandé.
- Effet inconnu ou contrôle inconnu (document d'une version future) : effet ignoré de façon
  documentée avec avertissement discret ou contrôle ramené au défaut ; jamais de panique à
  l'ouverture.
- Bords de tuiles : halo correct pour tous les effets spatiaux ; effets ponctuels (couleur,
  postérisation, bruit, vignette) sans halo ; golden multi-tuiles comparé au plein buffer.
- Undo/redo : exact pour ajout/suppression/édition/réordonnancement/activation d'effet et
  rastérisation ; un glissement de curseur coalescé forme une seule entrée.

## Critères d'acceptation

- [x] Alignement catalogue : les 31 identifiants d'effets et leurs contrôles/plages/défauts/
  choix correspondent exactement à `ui/lib/domain/catalog.dart` (test de parité Rust/Dart).
  **Vérifié** : `m8_catalog_parity.rs` (5 tests, dont contrôle/plage/défaut/choix et
  comportement par défaut = valeurs explicites) et `m8_catalog_parity_test.dart` (3 tests).
- [ ] Goldens synthétiques par effet (au moins un par catégorie, et un par effet pour les
  flous/distorsions/couleur/stylisation/demi-teintes/générateurs) produits par notre moteur,
  sur mires et documents libres ; identité pixel-exacte aux valeurs neutres listées ; alpha
  inchangé pour tous les effets non générateurs ; aucun NaN/infini.
  **Partiel** : 31 **empreintes FNV-1a 64 bits** sur mire 16×16
  (`goldens_synthetiques_des_31_effets`), identité pixel-exacte aux valeurs neutres
  (`identite_pixel_exacte_aux_valeurs_neutres`), bornes/non-NaN sur contrôles extrêmes,
  alpha préservé pour les effets ponctuels testés. **Reste** : aucun golden PNG/image,
  aucune validation perceptuelle ; les flous/distorsions peuvent propager l'alpha sur les
  pixels transparents (comportement documenté du module, différent de « alpha inchangé
  pour tous les effets non générateurs »).
- [ ] Déterminisme : deux rendus identiques → pixels identiques octet pour octet ; rendu par
  tuiles avec halo identique au rendu plein buffer (≤ 1 niveau d'écart sur les bords de tuile
  ou pixel-exact) ; `clouds`/`noise` reproductibles avec la même graine ; aucun appel au temps,
  RNG global ou réseau.
  **Partiel** : déterminisme octet, graines `clouds.seed`/`noise` par instance et absence
  d'horloge/RNG global/réseau testés ; **aucun rendu par tuiles ni halo** (évaluation en
  tampon plein), donc pas de golden multi-tuiles.
- [ ] Non destructif : ajout/modification/désactivation/réordonnancement/suppression d'effets
  ne modifie jamais les tuiles sources ; undo/redo restaure exactement la pile et le rendu ;
  la pile est sérialisée/relue à l'identique dans `.imgn` (params + ordre + enabled) ; un
  glissement de slider est coalescé en une entrée d'historique.
  **Non livré** : aucun type de pile/instance d'effet, aucune commande de session, aucune
  sérialisation `.imgn` d'effets, aucun undo/redo de pile ni coalescence de curseur.
- [ ] Empilement : deux effets non commutatifs (ex. `posterize` puis `gaussian` vs l'inverse)
  produisent des résultats distincts conformes à l'ordre ; effet désactivé = identité exacte ;
  opacité/masque/mode de fusion du calque s'appliquent après les effets ; cache invalidé
  correctement (même révision → même résultat, changement de contrôle → recalcul des tuiles
  touchées).
  **Non livré** : pas d'empilement évalué, pas de notion d'instance désactivée, pas de
  cache par révision ni de tests d'ordre non commutatif à travers une pile ; le panneau
  Effets ajoute seulement un libellé d'historique « Effet — <nom> ».
- [ ] Performance : effet ciblé sur 12 MP ≤ 2 s sur appareil cible (flous/distorsions inclus
  avec noyaux bornés) ; preview ≥ 30 fps sur viewport visible pour un slider (tuiles visibles
  uniquement) ; aucun calcul d'image en Flutter ; buffer mémoire borné (pas d'explosion pour
  rayon 200 px ou pile longue).
  **Non atteint / non mesuré** : campagne hôte (antérieure au commit de tête) : 12 cas sur
  13 sous 2 s mais **`bokeh` ≈ 2 029 ms > 2 000 ms** ; `oil` 1 696 ms (marge 15 %, coût
  O(r²)) ; `gaussian` 277 ms, `twirl` 229 ms ; défauts seuls, mono-thread, pas de preview
  tuilé ni de mesure Android ; mémoire pleine image `f32` ≈ 829 Mio (`gaussian`) / 692 Mio
  (`deband`) sur 12 MP.
- [ ] `displace` sans carte = identité ; avec carte = déplacement conforme au signe/échelle ;
  `clouds`/`noise` sans seed explicite respectent la graine fixe par instance ; `lens`/`oil`
  (présents au catalogue au-delà des 29 effets de la liste initiale) sont couverts.
  **Partiel vérifié** : `displace` sans carte = identité documentée ; graine de `noise`
  dérivée de l'instance et `clouds.seed` testées ; `lens` et `oil` implémentés et testés.
  **Reste** : aucun chemin de carte pour `displace` (identité uniquement).
- [ ] Aucun preset, asset, motif ou libellé propriétaire ; presets propres définis par nous ;
  aucun modèle/ONNX ; tests UI widget des panneaux d'effets verts, `flutter analyze` sans
  avertissement.
  **Partiel vérifié** : aucun asset/preset/modèle propriétaire ni ONNX ; aucune dépendance
  ML ; `ui/test/m8_effects_panel_test.dart` (10 tests) et `m8_catalog_parity_test.dart`
  (3 tests) verts ; `flutter analyze` sans problème. **Reste** : EFF-10 presets non livrés ;
  le panneau n'applique pas réellement d'effet.

## Écarts constatés lors de l'audit (2026-12-16)

- **Pile non destructive non intégrée** : `effects.rs` expose uniquement
  `apply_effect`/`apply_effect_defaults` sur une grille ; aucun `EffectInstance`, aucune pile
  de calque, aucune persistance `.imgn`, aucun cache par révision, aucun halo/tuilage, aucun
  parallélisme `rayon`. Le panneau Effets (`effects_panel.dart`) édite des contrôles et ajoute
  un libellé d'historique sur « Appliquer » sans consommer le moteur d'effets.
- **Formules** : plusieurs implémentations diffèrent des formules de référence ci-dessus
  (identifiants/contrôles/plages/défauts restent alignés) :
  - `gaussian` : toujours flou boîte par passes (`Brouillon` 1, `Normale` 2, `Haute` 3) au lieu
    de gaussien exact tronqué 3σ/4σ ; `motion` : `clamp(ceil(distance)+1, 2, 129)` au lieu de
    `min(64, ceil(distance))` ; `radial` : 12 échantillons en **rotation** angulaire
    (`amount·0,5°`) au lieu de projection radiale ; `zoom` : 12 échantillons à échelle
    centrée `1 + t·amount/100` au lieu de 16 à `1 − amount/100·t` ;
  - `bokeh` : grille 9×9 (81 points) dans le polygone, sans anti-aliasing de bord ;
    `lens` : 48 échantillons spirale d'or, poids des hautes lumières `luma > 0,5` ;
  - `bump` : amplitude `amount·0,01·scale·0,5` et `cos_x·sin_y`/`sin_x·cos_y` ; `pinch` :
    rayon 0,5·diagonale et `t^(2^amount)` ; `twirl` : `angle·t²` sans smoothstep ; `glass` :
    déplacement `±2·refraction` px ; `ripple` : déplacement radial concentrique ;
  - `unsharp` : par canal, flou boîte 2 passes (`σ = radius/2`), sans clamp local 3×3 ;
    `edges` : différence de flou boîte (`amount·0,02`) au lieu de Sobel ;
  - `vintage`/`crossProcess`/`bleach`/`sepia` : mélanges, contrastes, matrices et amplitudes
    différents (sépia par matrice standard mélangée, par ex.) ;
  - `displace` : identité sans carte, aucun chemin de carte ;
  - `clouds` : fBm 5 octaves ; `noise` : somme de 4 hachages, amplitude `amount·0,5` ;
  - espace de travail : `Buffer` = sRGB **droit** (non linéaire, non prémultiplié) pour
    l'ensemble des effets, avec échantillonnage bilinéaire prémultiplié local aux flous et
    distorsions, et non un espace de travail linéaire prémultiplié global comme indiqué dans
    certaines formules.
- **Tests** : `m8_effects.rs` (30 tests verts) couvre les 31 empreintes, l'identité neutre,
  le déterminisme, les bornes et l'alpha ; `m8_catalog_parity.rs` (5) aligne le catalogue ;
  Flutter `m8_effects_panel_test.dart` (10) et `m8_catalog_parity_test.dart` (3) verts.
  Aucun golden PNG, aucun test multi-tuiles/empilement, aucun cas `displace` avec carte.
- **Performance/mémoire** : voir `docs/benchmarks/M8-cpu.md` (bokeh > 2 s, oil 15 % de marge,
  tampons pleins non tuilés, campagne antérieure au commit de tête) et `docs/M8.md` §4.1,
  §4.5, §4.7.

## Différences assumées

- Les **31 effets** du catalogue M8 (y compris `lens` et `oil`, présents dans
  `catalog.dart` en plus des 29 nommés dans la commande de mise à jour) sont spécifiés et
  implémentés comme noyaux classiques déterministes dans le cœur pur/adaptateur CPU ; les
  formules, seuils, échantillonnages, normalisations et graines sont **définis par nous**.
  La référence publique documente les catégories et contrôles, pas les équations.
- Plusieurs effets sont des **approximations classiques** (flou de mouvement/radial/zoom par
  nombre borné d'échantillons, bokeh par noyau polygonal, verre par bruit de valeur haché,
  huile par Kuwahara simplifié, cristallisation par Voronoï sur grille, bande dessinée par
  postérisation + contours, tramage par grille tournée) : le rendu peut différer par des
  détails esthétiques de la référence ; les compromis précision/performance sont assumés et
  couverts par nos goldens.
- Les effets sont appliqués en linéaire prémultiplié pour les flous/distorsions/couleur ; les
  opérations de quantification (postérisation, tramage) s'effectuent en sRGB encodé car elles
  dépendent de la perception/quantification 8 bits ; ce mélange est documenté et testé.
- `displace` exige une carte fournie par l'utilisateur ; sans carte, identité explicite (pas
  de carte procédurale implicite). `noise` n'a pas de contrôle de graine dans le catalogue :
  la graine est fixe par instance pour garantir le déterminisme.
- EFF-09 remplissages reste porté par les outils/calques de remplissage existants (pas de
  nouvel effet `fill` dans la liste M8) ; EFF-10 presets sont nos propres jeux de paramètres.
- Pas de GPU en M8 : les effets sont calculés par le moteur CPU de référence (le viewport GPU
  pourra les reproduire en M9 sans changer le format) ; pas de flou par déconvolution ou ML.

## Adaptations Android

- Le panneau Effets existant (M1) liste les catégories et les 31 descripteurs ; la sélection
  d'un effet affiche ses contrôles (sliders, choix, couleurs, action `map` pour `displace`)
  dans le panneau unique à droite (ADR-0014), cibles ≥ 48 dp. Ajout/suppression/réordonnancement
  par boutons tactiles explicites (pas de drag-and-drop obligatoire) ; activation par
  interrupteur ; un bouton « Rastériser les effets » distinct et confirmé.
- Aperçu par tuiles visibles sur le thread de travail Rust avec indicateur discret si > 200 ms ;
  sliders coalescés à 30 fps minimum ; undo immédiat ; TalkBack annonce l'effet, ses contrôles
  et l'état activé/désactivé ; mode tablette/landscape conservé ; aucun libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-15 | M8 | Fiche rédigée, implémentation en cours | `docs/analysis/specs/M8/EFF-01-11-effets.md`, [ADR-0033](../../../adr/0033-retouche-classique-m8-et-effets.md), `core/imagin-core/src/effects.rs` (socle M8 en cours), `ui/lib/domain/catalog.dart` (31 descripteurs). |
| 2026-12-16 | Audit | Moteur pur et catalogue alignés et testés ; pile non intégrée, formules divergentes, bokeh > 2 s | `core/imagin-core/tests/m8_effects.rs` (30 verts), `m8_catalog_parity.rs` (5 verts), `ui/test/m8_effects_panel_test.dart` (10 verts), `ui/test/m8_catalog_parity_test.dart` (3 verts), `flutter analyze` vert ; `docs/benchmarks/M8-cpu.md` (campagne antérieure au commit de tête : bokeh ≈ 2 029 ms, oil 1 696 ms, gaussian 277 ms, twirl 229 ms) ; `docs/M8.md` §3, §4.1, §4.5, §4.7, §4.8. |
