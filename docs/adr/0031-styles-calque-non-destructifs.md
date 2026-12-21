# ADR-0031 — Styles de calque non destructifs : contour, ombres portées et remplissage

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, moteur de rendu CPU
- **Jalon** : M7

## Contexte

`docs/PLAN.md` §5 (M7) demande les styles de calque : contour, ombres,
remplissage, dégradés. `docs/FEATURES.md` porte `LYR-08` (styles de calque —
contour, ombres, remplissage, V1) et `LYR-09` (presets de style, V2, hors de
cette décision). Le parcours canonique n° 5 (PLAN §7.4) combine calques,
ombre portée et mode de fusion ; le n° 9 combine fond dégradé, formes
vectorielles et texte sur tracé.

Le contrat de domaine M7 existe dans `pixelity-core::styles` :

- `StrokePosition::{Outside, Center, Inside}` (`as_str`/`parse`, défaut
  cœur `Center`), `StyleStroke { color: Rgba8, width: f32, position }` ;
- `DropShadow { color: Rgba8, offset_x: f32, offset_y: f32, blur: f32,
  spread: f32 }` (alpha inclus dans `color`, décalages et rayon de flou en
  pixels, dilatation de silhouette avant flou) ;
- `LayerStyle { stroke: Option<StyleStroke>, shadows: Vec<DropShadow>, fill:
  Option<Fill> }` ; `Fill` est le remplissage vectoriel de l'ADR-0029
  (`Solid(Rgba8)`, `LinearGradient { start, end, stops }`,
  `RadialGradient { center, radius, stops }`) ;
- `Layer.styles` / `LayerNode.styles: Option<LayerStyle>` portent le style
  d'un calque ; côté Dart, `LayerStyleData`, `StyleStrokeData`,
  `DropShadowData` (défaut `offsetY = 4`, `blur = 8`, `spread = 0`,
  `position = 'outside'`) et `FillData` reflètent ce modèle.

Contraintes :

- **non destructif** : le style est une propriété du calque, jamais une
  écriture dans les pixels source ; modifier/retirer le style doit restaurer
  exactement le calque d'origine ;
- **pureté et cohérence** : la formule de composition finale (transformation,
  masque, opacité, mode de fusion, groupes, réglages, profil) reste celle de
  `pixelity-core::render` ; l'adaptateur `pixelity-render-cpu` produit seulement
  des assets rastérisés (ADR-0029) ;
- **application homogène** : un style doit s'appliquer de la même façon aux
  calques `Vector`, `Text` et `Raster` (silhouette = alpha du contenu du
  calque), sans chemin spécial dupliqué dans le compositeur ;
- **performance et cache** : un style coûteux (flou séparable, dilatation) ne
  doit être recalculé qu'à l'invalidation de la révision/empreinte du calque ;
- **déterminisme** : les flous et dilatations doivent être reproductibles
  bit à bit entre CPU/CI/macOS/Android, sans dépendre d'une bibliothèque de
  flou flottante non épinglée ;
- **budget binaire** : rester en Rust pur dans l'adaptateur (`rayon` pour le
  parallélisme), pas de crate de compositing lourde ;
- **clean-room** : sémantique inspirée des concepts publics de styles de
  calque (contour, ombre externe, remplissage) sans reprendre de code,
  d'asset ou d'interface propriétaire.

Options : appliquer les styles dans le compositeur pur (obligerait le cœur à
connaître le flou et la rasterisation, contraire à ADR-0029), les appliquer
comme des calques séparés insérés dans l'arbre (alourdit l'arbre, complique
masques/groupes/clipping et l'édition non destructive), ou les appliquer dans
l'adaptateur CPU sur la silhouette du calque avant le compositeur (asset
unique par calque, cache par révision, compositeur inchangé).

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Style appliqué dans `pixelity-core::render` | une seule fonction | introduit flou/dilatation/raster dans le domaine pur ; cache et précision difficiles ; viole la séparation M7 | élevé |
| B — Style éclaté en calques synthétiques (ombre, contour, remplissage) dans l'arbre | réutilise la composition existante | modifie la structure documentaire, l'historique, les masques, le panneau des calques et la sérialisation ; l'édition d'un style n'est plus atomique | élevé |
| C — Style appliqué dans `pixelity-render-cpu` sur la silhouette du calque, avant transformation/opacité/masque/fusion | non destructif, un seul asset par calque, cache invalidé par révision, compositeur et domaine inchangés, même traitement raster/texte/vecteur | coordonnées locales et débordement (halo) à gérer ; coût CPU des flous ; pas de style de groupe en M7 | moyen |
| D — Styles délégués au GPU uniquement | rapide en viewport | non déterministe pour les goldens/export, non disponible hors GPU ; viole ADR-0002 | inacceptable |

## Décision

**Option C** : `LayerStyle` est appliqué dans `pixelity-render-cpu` pour
produire l'asset RGBA8 du calque à partir de sa **silhouette** (canal alpha du
contenu raster, vectoriel ou texte rastérisé), dans le repère local du calque
et **avant** transformation, opacité, masque, mode de fusion et portée de
groupe appliqués par le compositeur pur. Le cache d'assets est invalidé par
`DocModel.revision` (et par l'empreinte du style/contenu).

### Ordre de construction de l'asset

Pour un calque portant un `LayerStyle` non vide :

1. **Silhouette** : produire la grille locale RGBA8 du contenu du calque —
   grille raster existante pour `LayerKind::Raster`, ou asset rastérisé du
   calque `Vector`/`Text` (ADR-0029/0030) — puis extraire son alpha `A` et sa
   couleur prémultipliée `C`. La silhouette est la région où `A > 0` ; le
   contenu d'origine n'est jamais modifié.
2. **Ombres portées** : calculer chaque ombre de `shadows` dans l'ordre de la
   liste et les peindre **derrière** la silhouette (de la première à la
   dernière, composition source-over). Chaque ombre est une silhouette
   dilatée par `spread`, décalée de `(offset_x, offset_y)`, floutée, colorée
   par `DropShadow.color` (alpha inclus).
3. **Contour** : ajouter le contour `StyleStroke` autour ou dans la
   silhouette selon `position` :
   - `Outside` : anneau extérieur d'épaisseur `width` (dilatation de la
     silhouette de `width` moins la silhouette d'origine, ou bord extérieur
     de même épaisseur) peint derrière la silhouette ;
   - `Center` : épaisseur répartie de part et d'autre du bord (`width/2`
     extérieur, `width/2` intérieur) ; la partie intérieure recouvre le bord
     de la silhouette ;
   - `Inside` : anneau intérieur d'épaisseur `width` (silhouette d'origine
     moins érosion de `width`), peint par-dessus la silhouette.
   La couleur du contour est `StyleStroke.color` (alpha inclus) ; `width` est
   bornée à `≥ 0` (un contour nul est ignoré).
4. **Remplissage** : si `LayerStyle.fill` est présent, peindre le
   remplissage (couleur unie ou dégradé `Linear`/`Radial` dans le repère
   local, mêmes règles de stops que ADR-0029) **sur la silhouette** du
   calque, avec la couverture alpha de la silhouette comme masque ; un
   remplissage semi-transparent se compose sur la silhouette. Les ombres et
   le contour calculés aux étapes 2–3 restent visibles à l'extérieur. Un
   `fill` `None` laisse la silhouette d'origine visible.
5. **Sortie** : quantifier une seule fois en `Tile` RGBA8 **droite** (non
   prémultipliée), bords hors document transparents, tuiles vides mémorisées
   comme dans le cache d'assets. Le compositeur pur applique ensuite la
   transformation du calque, son masque, son opacité, son mode de fusion, les
   groupes et les réglages/profils exactement comme pour un calque sans
   style.

### Application aux trois natures de calque

- **Calque vectoriel** : la silhouette est la couverture alpha du
  remplissage + contour du tracé rastérisé (`pixelity-render-cpu::vector`,
  ADR-0029) ; le style entoure/remplit/ombre cette forme. Le tracé reste
  éditable : déplacer un nœud invalide l'asset styles compris.
- **Calque texte** : la silhouette est la couverture alpha du texte façonné
  et rastérisé (`pixelity-render-cpu::text`, ADR-0030), y compris sur tracé ;
  le style s'applique aux glyphes comme à une forme. Modifier le texte, la
  police, la couleur ou le tracé invalide l'asset.
- **Calque raster** : la silhouette provient des tuiles du calque (`LayerContent::Raster`,
  canal alpha) ; le style est un effet non destructif sur l'alpha (contour,
  ombres, remplissage par-dessus). Un masque bitmap reste appliqué par le
  compositeur après le style (masque du calque, pas de la silhouette stylée).

### Cache et invalidation

- Un asset stylé est indexé par `(revision, node_id)` dans le cache d'assets
  de l'adaptateur (ADR-0029) ; `DocModel.revision` change à chaque édition
  documentaire (contenu, style, transformation, masque, calque, ordre) et
  invalide le cache comme pour les tuiles composées. Une empreinte du contenu
  du calque, de ses dépendances (tracé de texte, par ex.) et du style permet
  de réutiliser l'asset inchangé lors d'une révision touchant un autre
  calque, sans jamais servir un asset périmé.
- Les tuiles composées restent en cache par révision ; un changement de style
  ne recalcule que les tuiles de l'empreinte du calque et recompose les
  tuiles composites touchées (dirty-rect), pas tout le document.

### Flou et ombre : formules

- **Dilatation (`spread`, contour)** : opération morphologique sur l'alpha
  de la silhouette. En pratique, pour un rayon `r` (pixels, borné à un
  maximum raisonnable), on calcule une carte de distance euclidienne (ou une
  dilatation par noyau/disque vérifiée par la même géométrie) et on seuille
  la distance : `A_spread(p) = 1` si `dist(p, silhouette) ≤ r` (avec lissage
  d'anticrénelage sur le bord), `0` sinon ; pour `spread < 0` (non exposé en
  M7, `spread` est supposé `≥ 0`) une érosion symétrique serait utilisée.
  L'érosion du contour `Inside` utilise la distance signée à l'intérieur de
  la silhouette.
- **Flou séparable** : pour un rayon de flou `blur` (px), on prend
  `σ = blur / 2` (un `blur = 0` donne un flou nul, bord net). Le noyau
  gaussien discret 1D est
  `g(k) = exp(−k² / (2σ²)) / Σ_j exp(−j² / (2σ²))` pour
  `k ∈ [−⌈3σ⌉, +⌈3σ⌉]`, appliqué en deux passes séparables (horizontale puis
  verticale) sur le champ **alpha** (et, le cas échéant, sur la couleur
  prémultipliée) en `f32`, avec extension par zéro hors de la boîte de la
  silhouette dilatée. Une approximation par passes de flou boîte (3 passes
  pour approcher la gaussienne) peut être substituée si les mesures de
  performance l'exigent, à condition de rester déterministe et de documenter
  l'écart ; le noyau gaussien direct est la référence des goldens.
- **Alpha d'ombre** : soit `A_d(p)` l'alpha dilaté/décalé de la silhouette,
  `B(p) = (A_d * g_σ)(p)` son alpha flouté borné `[0, 1]` ; l'ombre est
  composée avec la couleur `C_s = DropShadow.color` (prémultipliée :
  `rgb_s = C_s.rgb × C_s.a`, `a_s = C_s.a`). La contribution de l'ombre au
  pixel est :
  `alpha_ombre(p) = a_s × B(p)` et
  `couleur_ombre_prémult(p) = rgb_s × B(p)`.
  Les ombres multiples sont empilées par composition source-over dans l'ordre
  de la liste, derrière la silhouette ; elles ne modifient pas la couleur de
  la silhouette elle-même. Le rayon de flou et la dilatation sont bornés
  (constantes documentées dans l'adaptateur) pour éviter des allocations
  démesurées sur des valeurs extrêmes ; les paramètres hors bornes sont
  écrêtés sans panique.
- **Bords de tuiles** : le flou, la dilatation et les ombres débordent de la
  boîte du contenu. L'adaptateur calcule la **boîte d'empreinte élargie** de
  chaque calque stylé (bornes du contenu + marges de contour, `|offset|`,
  `spread` et `3σ` ; arrondie à la grille de tuiles), et rastérise toutes les
  tuiles de cette empreinte en tenant compte de cette marge (ou calcule les
  tuiles voisines nécessaires en halo) afin qu'aucune couture n'apparaisse
  entre tuiles. Les pixels hors document restent transparents dans la grille
  finale, mais le halo peut influencer les pixels du bord du document (une
  ombre décalée vers l'intérieur reste correcte).

## Conséquences

- Positives :
  - styles **non destructifs** et réversibles : retirer `LayerStyle` restitue
    le calque d'origine sans réécriture de pixels ;
  - un seul chemin pour vecteur, texte et raster ; le compositeur pur reste
    inchangé et continue de porter transformations, masques, opacités, modes
    de fusion et profils ;
  - cache invalidé par révision/empreinte : un changement de style ne coûte
    que l'asset du calque et les tuiles composites touchées ;
  - flou séparable déterministe en `f32` avec formule et bornes explicites,
    testable par goldens et corpus synthétique ;
  - aucune dépendance supplémentaire (réutilisation de `tiny-skia`, `rayon`,
    géométrie de l'adaptateur), budget APK maîtrisé.
- Négatives / dette assumée :
  - **groupes** : un style porté par un calque `Group` n'est pas appliqué en
    M7 (le style s'applique aux calques `Vector`, `Text`, `Raster` ; un
    groupe peut toujours être stylé après aplatissement ou via ses enfants) ;
    le style de groupe avec silhouette composite (masques/enfants) est
    différé ;
  - **bords de tuiles et coût** : la boîte d'empreinte élargie peut couvrir
    beaucoup de tuiles pour un grand flou/décalage ; sur un calque plein
    document avec un flou important, le coût CPU peut dépasser une frame
    interactive (mesures et cache d'assets atténuent, mais pas de flou
    GPU en M7) ; les bords du document ne reçoivent pas de halo hors document
    (une ombre décalée hors cadre est coupée au cadre, comportement assumé) ;
  - **pas de biseau, de brillance, d'ombre interne, de contour dégradé multiple
    ou de motifs** en M7 : seuls contour uni, ombres externes multiples et
    remplissage uni/dégradés linéaire/radial sont couverts ; les presets de
    style (`LYR-09`) sont V2 ;
  - la formule gaussienne (ou son approximation boîte éventuelle) et la
    dilatation par distance peuvent différer de quelques niveaux d'alpha des
    rendus d'autres moteurs ; les goldens de référence sont les nôtres et les
    tests de styles sont en tolérance géométrique/alpha documentée ;
  - un contour `Center`/`Inside` sur une silhouette très fine ou un texte
    très petit peut combler des contre-formes (comportement lié à l'érosion
    d'alpha, borné et documenté) ;
  - le défaut de `StrokePosition` diffère entre le cœur (`Center`) et le
    modèle Dart (`outside`) : l'UI devra fixer explicitement la position
    envoyée au cœur pour éviter toute ambiguïté.
- Impacts : `core/pixelity-core/src/styles.rs`,
  `core/pixelity-render-cpu` (module de styles/effets sur silhouettes,
  intégration au cache d'assets et au renderer), tests unitaires des
  formules (dilatation, flou séparable, alpha d'ombre, ordre des ombres,
  contour extérieur/centré/intérieur, remplissage), goldens de styles sur
  raster/texte/vecteur, tests de cache/invalidation, budget performance,
  licence (aucune nouvelle dépendance).

## Réversibilité

Coût **faible à moyen**. `LayerStyle` est un champ additif du modèle
(`Layer.styles`, `LayerNode.styles`) et toute l'implémentation de rendu est
confinée dans l'adaptateur CPU (module de styles + intégration au cache
d'assets). On peut :

- remplacer les formules de flou/dilatation par une approximation boîte, un
  flou guidé ou une implémentation GPU (M9) derrière le même contrat d'asset,
  en mettant à jour les goldens de styles ;
- ajouter des effets (ombre interne, biseau, brillance, contour dégradé,
  style de groupe) de façon additive dans `LayerStyle` avec évolution `MINOR`
  du format natif ;
- changer l'ordre de peinture ou les bornes de paramètres sans toucher au
  compositeur ni aux documents existants.

Conditions de révision : dépôt d'un style de groupe nécessaire, coût CPU des
styles dépassant les budgets sur appareil cible, besoin de biseau/brillance
ou d'effets non couverts en M7, incohérence entre défauts cœur/Dart,
ou adoption d'un moteur de flou GPU. Le retour en arrière consiste à
désactiver l'application des styles dans l'adaptateur et à laisser le champ
`styles` ignoré à la lecture, sans migration de données (les calques
d'origine sont intacts).

## Références

- `docs/PLAN.md` §5 (M7), §6 (budgets), §7.1 (seuils effets), §7.4 (parcours
  5 et 9)
- `docs/ARCHITECTURE.md` §3.1 (non destructif, modes de fusion), §7.1–§7.3
- `docs/FEATURES.md` `LYR-08`, `LYR-09` (V2)
- `core/pixelity-core/src/styles.rs`, `core/pixelity-core/src/vector.rs` (`Fill`),
  `core/pixelity-core/src/layer.rs`, `core/pixelity-core/src/tree.rs`
- `ui/lib/domain/models.dart` (`LayerStyleData`, `StyleStrokeData`,
  `DropShadowData`, `FillData`)
- ADR-0002 (rendu CPU/GPU), ADR-0007 (tuiles), ADR-0018 (modèle de rendu),
  ADR-0029 (modèle vectoriel et assets CPU), ADR-0030 (texte)
- `docs/clean-room/JOURNAL-M7.md`
