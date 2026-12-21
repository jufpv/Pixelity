# ADR-0023 — Moteur de réglages pur et calques de réglage non destructifs

- **Statut** : accepté
- **Date** : 2026-12-14
- **Décideurs** : architecture cœur, rendu et UI
- **Jalon** : M5

## Contexte

`docs/PLAN.md` §5 (M5) demande « les réglages de l'interface, calques de réglage, presets,
avant/après » et le catalogue UI (`ui/lib/domain/catalog.dart`) expose **18 réglages** :
`exposure`, `whiteBalance`, `levels`, `curves`, `clarity`, `hsl`, `vibrance`, `colorBalance`,
`channelMixer`, `monochrome`, `colorReplace`, `invert`, `lut`, `sharpen`, `denoise`, `deband`,
`colorMatch` et `superResolution`. Le plan mentionne « 24 réglages » : l'écart de comptage avec
le catalogue est un écart documentaire à consigner dans `docs/PARITY.md`, les 18 descripteurs
réellement exposés par l'interface étant couverts ici.

En M4, `SessionState` enregistre bien des `AppliedAdjustment` et des calques
`LayerKind::Adjustment`, mais le compositeur ignore les nœuds `NodeKind::Adjustment` ; l'aperçu
du canevas est un `ColorFilter` Dart approximatif limité à quatre paramètres (`exposure`,
`contrast`, `saturation`, `temperature`). Il n'y a donc ni vérité pixel des réglages, ni
équivalence entre preview et rendu final, ni prise en compte des masques, opacités et modes de
fusion des calques de réglage.

Contraintes :

- calculs en **linéaire prémultiplié `f32`** (ADR-0003/0022), alpha préservé, résultat
  déterministe et testable sans UI, sans OS ni GPU ;
- même chemin de calcul pour l'aperçu viewport et le rendu final (export/goldens) ; **aucun
  calcul d'image en Dart** ;
- non-destructif : un réglage est une propriété de calque ou une opération d'arbre, jamais une
  réécriture des pixels sources ; annulation/rétablissement exacts par les instantanés COW
  (ADR-0017) ;
- calque de réglage appliqué aux calques inférieurs, avec opacité, masque et mode de fusion ;
- 18 descripteurs et leurs défauts alignés sur le catalogue UI ; dérogations stockées dans
  `ControlStore` sous le propriétaire `adj:<instance>` ;
- coût borné par tuile 256² pour tenir le budget preview ≥ 30 fps et un rendu final 12 MP
  ≤ 300 ms ;
- certaines opérations n'ont ni données ni modèle en M5 (`lut`, `colorMatch`,
  `superResolution`) : elles doivent être des identités explicites et documentées, pas des
  erreurs ni des approximations silencieuses.

## Options

| Option | Avantages | Inconvénients | Risque |
|---|---|---|---|
| A — Post-traitement global de la frame composée | simple, un seul passage sur l'image | pas de calques de réglage, ni masque/opacité/mode de fusion, ni ordre dans la pile ; recalcul complet de toute l'image à chaque changement ; incohérent avec l'arbre de rendu | fonctionnel insuffisant |
| B — Passe par calque dans l'arbre de rendu (`NodeKind::Adjustment`, `LayerNode.adjustment`) | non destructif, ordre et groupes respectés, masque/opacité/mode de fusion naturels, même code pour preview et rendu final, opérateurs purs testables | opérations spatiales limitées à la tuile 256² (bords tronqués), coût par pixel dans `compose_tile` | faible à moyen (seams spatiaux) |
| C — Shaders/filtres Dart côté Flutter | rapide à brancher côté UI, pas de changement Rust | deuxième implémentation des formules, pas de vérité finale, risque de double application, impossible à comparer aux goldens | élevé (divergence, maintenance) |
| D — Passe GPU dédiée | rapide pour le viewport | le rendu CPU reste la vérité de M5 et le GPU n'est prévu qu'en M9 ; double implémentation | moyen (hors jalon) |

## Décision

**Option B** : un moteur pur `pixelity-core::adjustments` applique les réglages dans l'arbre de
rendu via des calques de réglage, sur le même chemin pour le viewport et le rendu final.

### Moteur pur et résolution des contrôles

- `pixelity_core::adjustments` fournit :
  - les **descripteurs et défauts** des 18 réglages du catalogue (identifiants de contrôles,
    types, plages, choix, défauts, pas), alignés sur `ui/lib/domain/catalog.dart` par un test
    de parité ; un réglage ou un contrôle inconnu retombe sur l'identité ou le défaut, sans
    panique ;
  - `AdjustmentOp`, opérateur résolu prêt à être appliqué à un tampon :
    `AdjustmentOp::resolve(info: &AdjustmentInfo, owner_id: &str, controls: &ControlStore)`
    lit les dérogations via `ControlStore::number` / `choice` sous le préfixe
    `owner_id = "adj:<instance>"` (`AppliedAdjustment::owner_id`). Une valeur absente prend le
    défaut du descripteur ; une valeur numérique est bornée à la plage du descripteur et une
    valeur non finie est remplacée par le défaut ; un choix inconnu retombe sur le défaut ;
  - `AdjustmentOp::is_neutral()` : un opérateur dont les paramètres résolus sont neutres n'est
    pas appliqué (identité exacte, aucun pixel touché) ;
  - `AdjustmentOp::apply_buffer(&mut [LinRgba], width: u32, height: u32)` : point d'entrée
    unique, sans allocation obligatoire ni accès global, partagé par la composition par tuile
    et le rendu complet.
- `ControlStore` reste le magasin de dérogations explicites (`owner/control_id`) ; les
  actions de descripteur (`grayPoint`, `auto`, `smooth`, `file`, `source`) ne sont pas des
  valeurs persistantes : elles déclenchent une commande ou mettent à jour les contrôles
  concernés côté session/UI. `reset_owner` ne touche que le préfixe exact `adj:<instance>`.

### Formules définies par nous

Conventions communes : un pixel linéaire prémultiplié `P = (r, g, b, a)` est ramené en couleur
droite `x = (r/a, g/a, b/a)` si `a > 0` (un pixel d'alpha nul est inchangé), les opérations
portent sur `x`, puis le résultat est borné à `[0, 1]` et re-prémultiplié par l'alpha original.
`Y = 0,2126·r + 0,7152·g + 0,0722·b` désigne la luminance Rec. 709 de la couleur droite.
Sauf mention explicite, **l'alpha n'est jamais modifié**. `lerp(a, b, t)` est l'interpolation
linéaire bornée. Les conversions teinte/saturation/luminance sont calculées sur `x` linéaire.

| Réglage (`id`) | Contrôles principaux | Définition retenue |
|---|---|---|
| `exposure` | `exposure` (EV), `brightness`, `contrast`, `blackPoint`, `recovery`, `preserveLuminance` | `g = 2^E` ; `x₁ = g·x` ; `x₂ = x₁ + B·0,25` ; point noir `x₃ = max(0, (x₂ − 0,25·P)/(1 − 0,25·P))` ; récupération `x₄ = x₃ − R·smoothstep(0,75, 1, x₃)·0,25` ; contraste `x₅ = 0,18 + (x₄ − 0,18)·2^C`. Si `preserveLuminance` est actif, le contraste est appliqué à `Y` puis les canaux sont remis à l'échelle `Y'/Y` (dérive chromatique nulle) ; sinon il s'applique canal par canal. |
| `whiteBalance` | `temperature` (K), `tint` | Blanc cible `F(T, tint)` : chromaticité du corps noir/planckien approchée pour `T ∈ [2000, 11000]` K, décalage `Δy = tint/100·0,05` (tint > 0 vers le magenta, < 0 vers le vert). Adaptation de von Kries par matrice de Bradford entre `F` et D65 : `T = 6500` et `tint = 0` donnent exactement l'identité ; au-dessus de 6500 K l'image est réchauffée, en dessous refroidie. `grayPoint`/`auto` sont des actions UI qui calculent `temperature`/`tint` (point gris ou moyenne ligneuse en linéaire) et les écrivent dans les contrôles. |
| `levels` | `channel` (`RVBA`/Rouge/Vert/Bleu), `inBlack`, `gamma`, `inWhite`, `outBlack`, `outWhite` | Pour chaque canal coloré visé (`RVBA` = R, V, B liés ; l'alpha reste inchangé) : `t = clamp((x − E_n)/(max(E_b, E_n + 1/255) − E_n), 0, 1)`, `u = t^(1/γ)`, `x' = S_n + (S_b − S_n)·u`. Les valeurs par défaut (`0, 1, 1, 0, 1`) donnent l'identité. |
| `curves` | `channel` (`RVB`/R/V/B), `blackPoint`, `whitePoint`, `interpolation`, `smooth` | Table de 1024 entrées par canal, construite sur les points de contrôle (extrémités `blackPoint`/`whitePoint`, diagonale par défaut). `Linéaire` = segments droits ; `Catmull-Rom` = Hermite cubique à tangentes Catmull-Rom bornées aux extrêmes ; `Monotone` = Hermite cubique monotone de Fritsch–Carlson (défaut, `smooth` réinterpole en monotone). `RVB` applique la même table aux trois canaux ; valeurs par défaut = identité. |
| `clarity` | `clarity`, `texture`, `range` (`Tons moyens`/`Ombres`/`Hautes lumières`/`Tout`) | Flous gaussiens séparables par tuile : `σ_c = 24 px` pour la clarté, `σ_t = 1,5 px` pour la texture, bord de tuile répété (clamp). `D_c = Y − G_c(Y)`, `D_t = Y − G_t(Y)` ; masque de plage `m(Y)` = `4Y(1−Y)` (tons moyens), `(1−Y)²` (ombres), `Y²` (hautes lumières), `1` (tout). `Y' = Y + 0,6·clarity·m(Y)·D_c + 0,8·texture·D_t` ; canaux remis à l'échelle `Y'/Y` (si `Y ≤ ε`, ajout scalaire borné). |
| `hsl` | `band` (8 bandes), `hue`, `saturation`, `luminance`, `overlap` | Bandes centrées sur Rouge 0°, Orange 30°, Jaune 60°, Vert 120°, Cyan 180°, Bleu 240°, Violet 270°, Magenta 300°. Poids `w_b(H)` triangulaire lissé de demi-largeur `30° + 30°·overlap` ; pour la bande : `H' = H + w_b·hue`, `S' = clamp(S·(1 + w_b·saturation), 0, 1)`, `L' = clamp(L + w_b·luminance·0,5, 0, 1)`. Somme des contributions de bandes pondérée puis conversion inverse. |
| `vibrance` | `vibrance`, `saturation`, `skinProtect` | `S' = clamp(S·(1 + saturation)·(1 + vibrance·(1 − S)·k_peau), 0, 1)`, où `k_peau = 0,5` dans la plage de teinte peau `[15°, 50°]` (transition lissée) si `skinProtect` est actif, `1` sinon. Teinte et valeur inchangées. |
| `colorBalance` | `range`, `hue`, `amount`, `preserveLuminosity` | Direction chromatique `v = couleur_HSV(hue, 1, 1) − Y` (centrée, de moyenne nulle). Poids de plage `w` : ombres `(1−Y)²`, tons moyens `4Y(1−Y)`, hautes lumières `Y²` (somme 1). Lift (ombres) : `x' = x + amount·w·0,15·v` ; gamma (tons moyens) : `x'_i = x_i^(1/(1 + amount·w·0,5·v_i))` ; gain (hautes lumières) : `x' = x·(1 + amount·w·0,5·v)`. `preserveLuminosity` renormalise pour conserver `Y`. |
| `channelMixer` | `output` (R/V/B), `red`, `green`, `blue`, `monochrome` | Matrice 3×3 par canal de sortie ; la ligne sélectionnée est `(red, green, blue)` (défaut ligne identité : R = (1,0,0), V = (0,1,0), B = (0,0,1)). `x'_o = c_R·x_R + c_V·x_V + c_B·x_B`, canal non sélectionné inchangé. `monochrome` remplace les trois lignes par les poids de luminance résolus. |
| `monochrome` | `red`, `green`, `blue`, `tone`, `toning` | Poids normalisés `w_i = max(0, base_i + 0,5·delta_i) / Σ` avec `base = (0,2126, 0,7152, 0,0722)` ; `Y_w = w·x`. Couleur de virage `t` convertie en linéaire ; `x_virage = t·Y_w / max(Y(t), ε)` ; `x' = lerp(Y_w·(1,1,1), x_virage, toning)`. |
| `colorReplace` | `target`, `replacement`, `tolerance`, `softness` | Couleurs cibles/remplacement converties en linéaire ; distance normalisée `d = ‖x − cible‖/√3` ; poids `w = 1 − smoothstep(tolérance, tolérance + adoucissement, d)` ; `x' = lerp(x, remplacement, w)`. Cible ou remplacement absent, ou égaux : identité. |
| `invert` | `channel` (`RVB`/R/V/B/Alpha), `blend`, `opacity` | Pour `RVB`/R/V/B : `x'_c = 1 − x_c` sur le ou les canaux choisis. Pour `Alpha` : `a' = 1 − a` et les composantes prémultipliées sont remises à l'échelle par `a'/a` (RGB droit conservé) — seule exception à la préservation d'alpha. `blend` et `opacity` pilotent le mode de fusion et l'opacité du calque de réglage (mêmes règles que le nœud) ; `opacity` est aussi appliquée en mélange linéaire `lerp(x, x', opacity)` si le calque n'a pas d'opacité propre. |
| `lut` | `file` (`.cube`/`.3dl`), `intensity`, `interpolation` (`Trilinéaire`/`Tétraédrique`) | LUT 3D de taille `N` lue dans l'espace de travail linéaire ; coordonnées `p = clamp(x,0,1)·(N−1)`, interpolation trilinéaire ou tétraédrique ; `x' = lerp(x, L(x), intensity)`. **Sans fichier LUT chargé : identité documentée.** |
| `sharpen` | `amount`, `radius` (px), `threshold`, `halo` | `σ = radius`, flou gaussien de `Y` par tuile (bord clamp) ; détail `D = Y − G_σ(Y)` ; seuil `Dτ = sign(D)·max(0, abs(D) − threshold)` ; si `halo` actif, le sur-échantillon est borné au min/max 3×3 local ; `Y' = Y + amount·Dτ` ; canaux remis à l'échelle `Y'/Y`. |
| `denoise` | `luminance`, `chroma`, `detail`, `engine` | Filtre bilatéral local en espace luminance/opposants `(Y, Cb, Cr)` par tuile : rayon 1 (`Rapide`) ou 2 (`Qualité`, `IA locale`, faute de modèle) ; écart-type spatial 1 px, écart-type de plage piloté par `detail` (plus `detail` est élevé, plus les contours sont préservés) ; `Y` mélangé au filtré par `luminance`, `Cb/Cr` par `chroma`. Reconstruction RGB bornée. |
| `deband` | `strength`, `preserveDetail` | Ajout d'un bruit triangulaire déterministe (deux hachages de coordonnées) d'amplitude `strength/255`, pondéré par l'inverse du gradient local `(1 − preserveDetail·abs(∇Y))` pour casser les marches de quantification sans toucher les contours nets. Aucun état aléatoire global : une même image donne la même sortie. |
| `colorMatch` | `source`, `strength`, `method` | **Sans statistiques/image source ni points de contrôle fournis : identité documentée.** Avec données : `Statistiques` = transfert de Reinhard par canal en linéaire `x' = ((x − μ_cible)/(σ_cible + ε))·σ_source + μ_source` ; `Histogramme` = correspondance des quantiles ; `Points de contrôle` = segments linéaires par canal ; résultat mélangé par `strength`. |
| `superResolution` | `factor`, `denoise`, `face`, `engine` | **Sans modèle ONNX chargé : identité documentée** (aucun rééchantillonnage, dimensions du document inchangées en M5) ; les contrôles sont conservés et exposés pour le branchement du modèle en M8. |

### Calque de réglage dans l'arbre de rendu

- `NodeKind::Adjustment` et `LayerNode.adjustment: Option<AdjustmentOp>` portent le réglage
  résolu ; `DocModel::from_layers_with_render(...)` reçoit les couples `(id de calque, op)` des
  calques de réglage actifs (les calques désactivés, contournés par `previewBypass` ou sans
  opérateur neutre n'y figurent pas). Le calque `LayerKind::Adjustment` reste dans la vue
  aplatie avec son `adjustment_instance` / propriétaire `adj:<instance>`, son nom
  `Réglage — <nom>` et son sous-titre ; l'état de session continue d'exposer
  `applied_adjustments` pour le panneau et l'historique.
- Composition (`pixelity_core::render`) : l'arbre est parcouru du bas vers le haut. En
  rencontrant un nœud `Adjustment`, le tampon courant de la tuile contient déjà tous les
  calques inférieurs du même groupe. L'opérateur est appliqué à une copie du tampon
  (`AdjustmentOp::apply_buffer`), puis la copie ajustée est fusionnée dans la base avec le
  coefficient `opacité du nœud × masque du nœud` (couverture lue comme pour un calque,
  éventuellement échantillonnée selon la transformation) et le mode de fusion du nœud : en
  `Normal`, `lerp(base, ajusté, facteur)` ; pour les autres modes, `lerp(base,
  composite(base, ajusté, blend), facteur)`. Un ajustement neutre ou une couverture nulle
  laisse la base strictement inchangée.
- Un groupe qui contient un calque de réglage est composé **isolément** : le réglage ne voit
  que les enfants inférieurs de son groupe et ne fuit pas dans le tampon parent. Un calque de
  réglage placé sous des calques supérieurs ne les affecte pas ; le déplacer dans la pile
  change son effet sans réécrire aucun pixel.
- **Même chemin pour preview et rendu final** : `CpuRenderer` (viewport) et
  `compose_document` (goldens, export) appellent tous deux `compose_tile`/`compose_node` avec
  les mêmes `AdjustmentOp` et le même tampon linéaire prémultiplié. Flutter ne calcule aucune
  image de réglage : il envoie les valeurs de contrôles et affiche la frame Rust (ADR-0024).
- **Opérations spatiales locales à la tuile** : `clarity`, `sharpen`, `denoise` et `deband`
  opèrent sur le tampon 256×256 de la tuile courante avec un bord répété (clamp). Aux bords
  internes de tuiles, le voisinage est donc tronqué : des écarts de quelques pixels peuvent
  apparaître sur les opérations spatiales, d'amplitude bornée par le rayon du noyau. Cette
  limite est assumée en M5 ; un halo de tuile ou un passage plein cadre pourra la lever sans
  changer ni les commandes ni l'API des opérateurs. Les opérations purement ponctuelles
  (exposition, niveaux, courbes, couleur, canaux, inversion, LUT, etc.) sont exactes par
  construction sur chaque tuile.
- **Identités documentées** : `lut` sans fichier, `colorMatch` sans source/statistiques et
  `superResolution` sans modèle sont des identités strictes (aucun pixel modifié), exposées
  dans l'instantané et testées. Elles ne bloquent ni l'application du calque ni l'historique.

## Conséquences

- Positives :
  - les 18 réglages du catalogue sont couverts par un seul moteur pur, testable sans UI et
    identique entre viewport et rendu final ;
  - les calques de réglage respectent ordre, groupes isolés, masque, opacité et mode de fusion,
    sans écraser les pixels ;
  - `ControlStore` et le propriétaire `adj:<instance>` unifient toutes les valeurs, ce qui rend
    copier/coller et presets triviaux (ADR-0024) ;
  - les identités sans données/modèle sont explicites et sans surprise ;
  - aucun Newton/GPU/FS : respect des règles de dépendance de `pixelity-core`.
- Négatives / dette assumée :
  - les opérations spatiales (`clarity`, `sharpen`, `denoise`, `deband`) souffrent de la
    troncature aux bords de tuiles 256² ; les grands rayons de netteté (jusqu'à 50 px) sont
    approximés localement ;
  - les formules sont définies par nous faute de spécification publique exacte : leur écart
    perceptuel avec la référence doit rester dans les seuils ΔE00/SSIM du §7.1 ;
  - les calques de réglage invalident tout le canevas au moindre changement de contrôle
    (ADR-0024), car un réglage peut affecter tous les pixels ;
  - 18 réglages couverts contre 24 annoncés par le plan : l'écart de comptage est assumé et à
    refléter dans la parité ;
  - `lut`, `colorMatch` et `superResolution` ne produisent aucun effet visible sans données ou
    modèle ; le chargement LUT/ML arrive avec M6/M8 ;
  - le contrôle `clip` (écrêtage sur le calque inférieur) visible dans la maquette UI M1 n'est
    pas implémenté comme masque d'écrêtage en M5 ; il reste une propriété d'UI sans effet moteur
    documenté.
- Impacts :
  - `pixelity-core` : `adjustments` (descripteurs, 18 opérateurs, `apply_buffer`), `render`
    (nœud `Adjustment`, masque/opacité/blend, groupes isolés), `tree`, `controls`, `layer`,
    tests unitaires et goldens ;
  - `pixelity-app` : résolution des opérateurs depuis `AppliedAdjustment` et `ControlStore`,
    construction du `DocModel` enrichi, commandes de contrôles ;
  - `pixelity-ffi` : aucun nouvel opérateur exposé, les contrôles transitent déjà par
    `SetNumber`/`SetChoice`/`ResetOwner` (contrat 0.5.0, ADR-0024) ;
  - Flutter : retrait du filtre Dart sur les frames Rust, panneaux pilotés par descripteurs ;
  - tests : neutralité des défauts, parité descripteurs, 18 réglages sur mires, calques de
    réglage masqués/opacité/blend, undo, cohérence viewport/rendu final, goldens M5.

## Réversibilité

Coût **faible à moyen**. Les opérateurs sont des valeurs `AdjustmentOp` résolues et appliquées
derrière `apply_buffer` ; on peut :

- ajouter ou remplacer un opérateur sans toucher au compositeur ni aux commandes ;
- déplacer les opérations spatiales vers un calcul avec halo de tuile ou plein cadre si les
  coutures deviennent visibles, en conservant la signature `apply_buffer` ;
- brancher plus tard des opérateurs GPU en réutilisant les mêmes formules comme référence CPU
  (test de cohérence ΔE00, ADR-0002/0009 de M9) ;
- remplacer une identité documentée (`lut`, `colorMatch`, `superResolution`) par une
  implémentation réelle sans changer le contrat de calque ni l'historique.

Conditions de révision : écart aux seuils de parité, plaintes sur les bords de tuiles,
besoin d'écrêtage `clip`, ajout de réglages au-delà des 18 du catalogue, ou profil de
performance imposant un cache par calque de réglage. Retirer le nœud `Adjustment` de l'arbre
ramènerait au post-traitement global de l'option A, mais casserait les calques masqués et
l'ordre dans la pile.

## Références

- `docs/PLAN.md` §5 (M5), §6 (budget), §7.1 (seuils)
- `docs/FEATURES.md` `ADJ-01` à `ADJ-18`, `LYR-10`, `AIM-01`, `AIM-04`
- `ui/lib/domain/catalog.dart` (18 `AdjustmentSpec`, plages, défauts, pas, libellés)
- `docs/analysis/specs/M5/` (fiches `ADJ-01` à `ADJ-18`, `LYR-10`)
- ADR-0003 (modèle couleur), ADR-0007 (tuiles), ADR-0017 (historique),
  ADR-0018 (modèle de rendu dérivé), ADR-0020 (pinceau pur), ADR-0022 (couleur et profils),
  ADR-0024 (aperçu temps réel, avant/après, histogramme, presets)
- `docs/clean-room/JOURNAL-M5.md`
