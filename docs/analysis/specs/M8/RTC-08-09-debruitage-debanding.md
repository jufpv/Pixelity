# RTC-08 / RTC-09 — Débruitage et débanding (classiques déterministes)

- Statut : spécifié — opérateurs M5 réécrits conformes et testés isolément ; contrat halo non branché dans render.rs (audit 2026-12-16, base bc51d9a)
- Domaine : retouche
- Cible : V1 (RTC-08) / V2 (RTC-09)
- Jalon : M8

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:denoise — https://support.apple.com/guide/pixelmator-pro/pixb11dfe403/mac | 2026-12-15 | Guide v5.0 : réduction du bruit de luminance et de couleur, préservation des détails réglable, choix du moteur (rapide/qualité/IA locale) (reformulé). |
| SRC-02 | G:deband — https://support.apple.com/guide/pixelmator-pro/pix8742a8b3c/mac | 2026-12-15 | Guide v5.0 : réduction des effets de bandes dans les dégradés, avec intensité et préservation des détails (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-15 | Réglages `denoise` (« Débruitage », catégorie Détail) : `luminance` 0..1 (défaut 0,2), `chroma` 0..1 (défaut 0,3), `detail` 0..1 (défaut 0,7), `engine` choix `Rapide`/`Qualité`/`IA locale`. `deband` (« Débanding », catégorie Détail) : `strength` 0..1 (défaut 0,5), `preserveDetail` 0..1 (défaut 0,6). |
| SRC-04 | `docs/FEATURES.md` §7 (RTC-08, RTC-09), `docs/PLAN.md` §5 (M8), `docs/ARCHITECTURE.md` §3.1, §3.2, §7.3 | 2026-12-15 | RTC-08 : débruitage classique déterministe en M8, IA locale optionnelle en M11 ; RTC-09 débanding V2 ; réglages non destructifs (calques de réglage/pile d'effets), alpha préservé, traitement par tuiles. |
| SRC-05 | `core/pixelity-core/src/adjustments.rs` (M5), ADR-0023, ADR-0033 | 2026-12-15 | Descripteurs M5 déjà alignés sur le catalogue : `denoise` (filtre bilatéral local en luminance/opposants, moteurs `Rapide` rayon 1, `Qualité`/`IA locale` rayon 2, `IA locale` faute de modèle = repli classique) et `deband` (bruit triangulaire déterministe haché, pondéré par l'inverse du gradient) ; ADR-0033 confirme le repli classique M8 et l'absence de dépendance ML obligatoire. |
| SRC-06 | Documentation publique des filtres bilatéraux et du tramage TPDF déterministe | 2026-12-15 | Concepts publics de filtre bilatéral (domaine spatial × domaine de plage), de préservation de contours et de tramage triangulaire ; formules retenues définies par nous. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Réduire le bruit d'une image (grain de luminance et taches de couleur) et atténuer les bandes
de quantification des dégradés, par des traitements classiques déterministes rapides, sans
téléchargement ni modèle IA, tout en préservant les contours et en restant réversible par
réglage non destructif.

## Comportement attendu

- Entrées : composite ou calque selon l'emplacement du réglage/effet (`denoise`/`deband`
  existent comme réglages M5 et comme effets/pile non destructive M8), paramètres résolus depuis
  le catalogue, éventuelle opacité/masque de calque de réglage. Un opérateur neutre est ignoré.
- Sorties : tampon linéaire prémultiplié modifié, alpha strictement inchangé ; paramètres
  conservés dans l'instance/calque et l'historique (réglage non destructif, aucune réécriture
  des tuiles sources). Pour `deband`, le tramage est appliqué dans le domaine encodé sRGB avant
  quantification 8 bits d'export/affichage, de façon déterministe.
- Non destructif : oui — réglage/effet dans la pile, annulable/rétablissable exactement par
  snapshot COW ; l'activation/désactivation d'un réglage `denoise`/`deband` restaure l'image
  d'origine.
- Interaction avec : calques de réglage (ordre de la pile, masques, opacité, mode de fusion),
  pile d'effets (EFF-11), preview/final (mêmes formules ; le preview peut être calculé par
  tuiles/échelle réduite mais le rendu final est identique au calcul pleine résolution),
  historique, export PNG/JPEG (quantification 8 bits après `deband`).
- Moteur `IA locale` : en M8, sans modèle installé (`pixelity-ml` est un socle optionnel M11),
  il se comporte exactement comme `Qualité` (repli classique documenté, aucune erreur, aucun
  téléchargement, aucune dépendance ONNX). Le choix est conservé pour M11.

## Paramètres

### `denoise`

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `luminance` | curseur | 0..1 | 0,2 | 0,01 | % (affichage) | Part de la composante de luminance remplacée par le filtre. |
| `chroma` | curseur | 0..1 | 0,3 | 0,01 | % (affichage) | Part des composantes de chrominance remplacée par le filtre. |
| `detail` | curseur | 0..1 | 0,7 | 0,01 | % (affichage) | Élevé = seuil de plage plus étroit, contours mieux préservés (moins de mélange). |
| `engine` | choix | `Rapide`, `Qualité`, `IA locale` | `Rapide` (catalogue) | — | — | `Rapide` = rayon 1 ; `Qualité` = rayon 2 ; `IA locale` = repli `Qualité` en M8. |

### `deband`

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `strength` | curseur | 0..1 | 0,5 | 0,01 | % (affichage) | Amplitude du tramage/lissage de bandes. |
| `preserveDetail` | curseur | 0..1 | 0,6 | 0,01 | % (affichage) | Réduit l'action dans les zones à fort gradient. |

### Paramètres internes (définis par nous)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| Rayon `denoise` `Rapide` | entier | fixe | 1 | Fenêtre 3×3. |
| Rayon `denoise` `Qualité` | entier | fixe | 2 | Fenêtre 5×5. |
| Écart-type spatial | flottant | fixe | `1,0` (`Rapide`) / `1,8` (`Qualité`) | En pixels ; noyau gaussien séparable. |
| Écart-type de plage de luminance | flottant | 0,02..0,25 | `0,08·(1 − 0,85·detail)` | En luminance linéaire normalisée ; décroît avec `detail`. |
| Écart-type de plage de chrominance | flottant | 0,03..0,35 | `0,15·(1 − 0,6·detail)` | En composantes chromatiques normalisées. |
| Seuil de gradient pour `deband` | flottant | 0,01..0,2 | `0,04 + 0,08·(1 − preserveDetail)` | Sur luminance encodée sRGB (Sobel). |
| Amplitude de tramage max | flottant | fixe | `1,5/255` | À `strength = 1`, avant pondération par le gradient. |

## Algorithme de référence

Défini par nous, déterministe, sans aléa global, sans temps, sans ML. Travail en linéaire
prémultiplié `f32` pour `denoise` ; pour `deband`, travail sur la luminance/les canaux encodés
sRGB (là où la quantification 8 bits crée les bandes) avec retour au linéaire pour la
composition.

### RTC-08 — Débruitage classique

1. **Neutralité.** Si `luminance = 0` et `chroma = 0`, l'opérateur est neutre (`is_neutral`) :
   aucun pixel n'est modifié, identité exacte. `engine` inconnu → `Rapide` ; `IA locale` →
   `Qualité` en M8 (repli documenté).
2. **Conversion.** Dé-prémultiplier (`α = 0` ignoré, alpha inchangé), convertir la couleur
   linéaire en luminance et chrominance : `Y = 0,2126·R + 0,7152·G + 0,0722·B`,
   `Cb = (B − Y)/1,8556`, `Cr = (R − Y)/1,5748` (opposants usuels Rec. 709 ; définis par nous
   pour ce filtre). Pour l'alpha partiel, traiter la couleur droite et re-prémultiplier.
3. **Filtre bilatéral de luminance.** Rayon `r = 1` (`Rapide`) ou `2` (`Qualité`). Pour chaque
   pixel `p`, parcourir les voisins `q` dans la fenêtre `(2r+1)²` :
   `w(q) = exp(−‖p−q‖²/(2σ_s²)) · exp(−(Y(p)−Y(q))²/(2σ_rY²))`, avec
   `σ_rY = 0,08·(1 − 0,85·detail)` (borné `≥ 0,02`) ; moyenne pondérée
   `Y_f(p) = Σ w(q)·Y(q) / Σ w(q)`. Les bords de tuile sont traités avec un halo de rayon `r`
   (ou en calculant le tampon étendu) pour éviter les coutures ; bords du document = clamp.
   `Y' = lerp(Y, Y_f, luminance)`.
4. **Filtre bilatéral de chrominance.** Même fenêtre et même noyau spatial, avec un noyau de
   plage plus large sur la distance chromatique `‖C(p) − C(q)‖` :
   `σ_rC = 0,15·(1 − 0,6·detail)` (borné `≥ 0,03`) ; calculer `C_f(p)` et
   `C' = lerp(C, C_f, chroma)`. Filtrer `Cb` et `Cr` avec le même poids (pas de dérive de
   teinte), ou appliquer le filtre vectoriel aux deux composantes.
5. **Reconstruction.** `R' = Y' + 1,5748·Cr'`, `B' = Y' + 1,8556·Cb'`,
   `G' = (Y' − 0,2126·R' − 0,0722·B')/0,7152` ; borner chaque canal `[0,1]`, re-prémultiplier par
   l'alpha d'origine (inchangé). Aucune valeur non finie (`Σ w > 0` car le voisin central a
   toujours un poids > 0). Traitement par tuiles avec halo, parallélisme déterministe
   éventuel.

### RTC-09 — Débanding classique

1. **Neutralité.** `strength = 0` → identité exacte. Travailler sur les canaux encodés sRGB
   `[0,1]` (après dé-prémultiplication ; l'alpha reste inchangé et n'est pas tramé).
2. **Carte de platitude.** Calculer la luminance encodée
   `Y_enc = 0,2126·R_enc + 0,7152·G_enc + 0,0722·B_enc`, puis le gradient par Sobel 3×3
   `g = sqrt(Gx² + Gy²) / 4` (normalisé). Poids de préservation des détails
   `w_g = 1 − smoothstep(0,1, g / seuil)` avec `seuil = 0,04 + 0,08·(1 − preserveDetail)` ;
   les zones plates (`g` faible) reçoivent `w_g ≈ 1`, les contours nets `w_g ≈ 0`.
3. **Lissage doux des marches (optionnel borné).** Dans les zones plates uniquement, appliquer
   une moyenne 3×3 gaussienne légère `G_3(x)` (noyau `[1,2,1]/4` séparable) mélangée à la
   valeur d'origine par `λ = 0,25·strength·w_g` : `x₁ = lerp(x, G_3(x), λ)`. Ce lissage réduit
   les micro-marches de quantification sans toucher les contours (`w_g → 0`). Bords de tuile :
   halo 1 px (ou tampon étendu).
4. **Tramage triangulaire déterministe (TPDF).** Pour chaque pixel `(x,y)` (coordonnées entières
   document, indépendantes de la tuile) et chaque canal, générer deux variables uniformes
   pseudo-aléatoires déterministes `u₁ = hash01(x, y, canal, 0)`, `u₂ = hash01(x, y, canal, 1)`
   par hachage entier stable (mélange splitmix64, taux 0..1) ; la somme `d = (u₁ + u₂ − 1)`
   suit une distribution triangulaire centrée en 0, de support `[-1,1]`. Amplitude
   `A = strength·(1,5/255)·w_g` ; ajouter `x₂ = x₁ + A·d` (même amplitude pour R/V/B ou
   indépendante par canal — on retient **indépendante par canal** pour casser aussi les bandes
   colorées, définie par nous), puis quantifier en 8 bits par arrondi déterministe
   `round(clamp(x₂,0,1)·255)` lors de la sortie/écriture. Aucun état aléatoire global, aucune
   graine temporelle ; deux rendus du même document produisent exactement les mêmes octets.
   Le tramage est appliqué une seule fois au moment de la quantification finale (le buffer
   interne reste en `f32` ; si le rendu final ré-échantillonne/quantifie, la même formule est
   réappliquée de façon cohérente et documentée dans les tests golden).
5. **Ordre et coexistence.** `deband` et `denoise` sont des opérations indépendantes de la pile ;
   l'ordre est celui des calques/effets (non commutatif). Un masque/opacité de calque de
   réglage module le résultat comme pour les autres réglages M5 (la modulation s'applique
   après calcul de l'opérateur ; pour `deband`, le tramage est pondéré par l'alpha du masque
   avant quantification).

## Cas limites

- `luminance = 0, chroma = 0` (`denoise`) ou `strength = 0` (`deband`) : identité exacte,
  aucune entrée d'historique utile, aucune modification de tuile.
- Image 1×1 ou 1×N : fenêtres bornées au document (clamp), poids central > 0, pas de division
  par zéro, résultat fini.
- Pixels noirs (`Y = 0`) ou blancs (`Y = 1`) : le filtre peut légèrement décaler vers les
  voisins, bornage `[0,1]` ; le tramage est borné et quantifié sans dépassement.
- Alpha 0 : pixel ignoré (non filtré, non tramé), alpha préservé ; alpha partiel : couleur
  droite filtrée puis re-prémultipliée ; pas de fuite de couleur des pixels transparents dans
  les voisins (poids nul si alpha nul dans le filtre bilatéral).
- `detail = 1` : `σ_r` étroit, préservation maximale des contours, réduction du bruit plus
  douce ; `detail = 0` : lissage plus large ; monotonicité attendue sur mires bruitées.
- `engine = IA locale` sans modèle : repli silencieux sur `Qualité` (comportement identique
  au golden `Qualité`), aucun appel réseau/ONNX, aucune erreur.
- Très grandes images 12 MP : filtre bilatéral borné (25 voisins max par pixel et par
  composante), traitement par tuiles avec halo ; budget < 2 s sur appareil cible ; mémoire
  bornée ; parallélisme déterministe sans modifier le résultat.
- Dégradés parfaits (sans bande) : le tramage ajoute un bruit imperceptible d'amplitude
  ≤ 1,5/255 à `strength = 1`, pas de dégradation visible ; les contours nets sont préservés
  par `w_g`.
- Undo/redo et preview/final : réglage non destructif, restauration exacte des paramètres et
  du rendu ; le rendu final avec quantification applique la même formule que le preview
  (goldens comparables).

## Critères d'acceptation

- [x] Identité exacte (goldens pixel-exacts) à paramètres neutres pour `denoise` et `deband` ;
      alpha strictement inchangé pour tous les pixels.
      **Vérifié** : `denoise_neutre_si_luminance_et_chroma_nuls`,
      `denoise_alpha_determinisme_et_cas_limites` (alpha conservé, pixels transparents
      intacts), `deband_neutre_quantifie_alpha_et_deterministe` (strength 0 = identité exacte,
      alpha conservé, déterminisme) ; comparaisons exactes de buffers (pas de PNG).
- [ ] Débruitage sur mire bruitée synthétique (bruit gaussien déterministe ajouté à un aplat
      et à un dégradé) : l'écart-type du bruit diminue de façon monotone avec `luminance` et
      `chroma`, sans décaler la moyenne de luminance ; sur une mire à contour net, le contraste
      du contour est mieux conservé à `detail = 1` qu'à `detail = 0`.
      **Partiel vérifié** (`denoise_bilateral_reduit_le_bruit_et_suit_les_controles`,
      `denoise_detail_preserve_les_contours`) : décroissance monotone de l'écart-type luminance
      et de la variance chroma pour 0→1, moyenne de luminance stable à ±0,02 sur aplat bruité,
      contraste de contour mieux préservé à `detail=1` (0,05 ± 0,01). **Reste** : pas de mire
      dégradée bruitée ni de golden PNG.
- [x] `engine = Rapide` et `Qualité` : `Qualité` réduit au moins autant le bruit que `Rapide`
      sur la mire ; `IA locale` produit exactement le même résultat que `Qualité` en M8 (golden
      d'égalité), aucune dépendance ONNX/ML.
      **Vérifié** : `denoise_moteurs_rapide_qualite_ia_locale` (Rapide rayon 1, Qualité rayon 2
      `σ_s=1,8`, `IA locale == Qualité` exactement, moteur inconnu → Rapide, Qualité ≤ Rapide en
      écart-type) ; aucune dépendance ML.
- [ ] Débanding : sur un dégradé 8 bits quantifié présentant des bandes visibles, `strength`
      croissant réduit la longueur des paliers/la visibilité des bandes (mesure de gradient
      local lissé ou écart-type des marches) ; `preserveDetail` élevé laisse les contours nets
      intacts ; le tramage est reproductible octet pour octet entre deux exécutions et
      indépendant de l'ordre des tuiles.
      **Partiel vérifié** (`deband_tpd_lisse_les_bandes_et_preserve_les_contours`) : tramage
      TPDF borné à ±2 niveaux sur aplat (attendu ~1,5/255), hachages indépendants par canal,
      contour intact à `preserveDetail=1` (< 1/255) vs lissé à 0, déterminisme ;
      `deband_tuiles_avec_halo_et_coordonnees_document` vérifie l'égalité tuile+halo/origine
      et plein buffer. **Reste** : pas de mesure chiffrée de longueur de paliers sur dégradé
      quantifié, pas de test de stabilité d'ordre des tuiles au-delà du halo manuel.
- [ ] Aucune couture entre tuiles 256² pour `denoise` et `deband` (golden multi-tuiles comparé
      au rendu plein buffer, différence ≤ 1 niveau sur les bords de tuile ou pixel-exact selon
      le halo) ; résultat identique en preview et en rendu final.
      **Bloqué par l'intégration** : les opérateurs exposent `tile_halo()` (denoise 1/2, deband
      1) et `apply_buffer_at(origin)`, et le test manuel `deband_tuiles_avec_halo_et_
      coordonnees_document` passe ; mais `render.rs` appelle toujours
      `op.apply_buffer(..., TILE_SIZE, TILE_SIZE)` par tuile sans tampon étendu ni origine :
      **coutures/TPDF local possibles dans le rendu multi-tuiles réel**, pas de test renderer
      ni preview/final.
- [ ] Non-destructif : activation/désactivation et undo/redo restaurent exactement le rendu et
      les paramètres ; une modification de masque/opacité de calque de réglage est prise en
      compte.
      **Reste** : opérateurs M5 (calques de réglage) avec `is_neutral` et buffers ; aucun test
      M8 dédié d'activation/désactivation/undo avec masque/opacité pour denoise/deband (les
      mécanismes M5 existants ne sont pas rejoués ici).
- [ ] Performance : `denoise` et `deband` sur 12 MP ≤ 2 s sur appareil cible (budget M8) ;
      slider en preview ≥ 30 fps sur viewport visible ; tests unitaires et goldens internes
      déterministes ; aucun calcul d'image en Flutter.
      **Partiel** : les chiffres du benchmark (`denoise_grid` 437 ms, `deband_grid` 205 ms)
      portent sur les anciennes fonctions utilitaires de `auto_retouch.rs`, **pas** sur les
      opérateurs M5 réécrits (`adjustments.rs`) qui ne sont pas mesurés en 12 MP ; preview
      30 fps et Android non mesurés ; aucun calcul d'image en Dart.
- [x] Aucun libellé de marque ; aucun asset/modèle propriétaire.
      **Vérifié** : aucune dépendance ML/modèle/asset ajouté ; tests sur mires synthétiques.

## Écarts constatés lors de l'audit (2026-12-16, base `bc51d9a`)

- **Opérateurs M5 réécrits conformément à la fiche** (`core/pixelity-core/src/adjustments.rs`) :
  - `denoise` : filtre bilatéral linéaire en luminance/opposants Rec. 709 ; `Rapide` rayon 1
    (`σ_s = 1,0`), `Qualité` et `IA locale` rayon 2 (`σ_s = 1,8`), `σ_rY =
    clamp(0,08·(1 − 0,85·detail), 0,02, 0,25)`, `σ_rC =
    clamp(0,15·(1 − 0,6·detail), 0,03, 0,35)`, mélange `luminance`/`chroma`, alpha conservé,
    pixels transparents ignorés ; moteur inconnu → `Rapide`.
  - `deband` : luminance encodée sRGB, Sobel 3×3 de platitude, `w_g = 1 − smoothstep(g/seuil)`
    avec `seuil = clamp(0,04 + 0,08·(1 − preserveDetail), 0,01, 0,2)`, lissage gaussien 3×3
    `[1,2,1]` pondéré `λ = 0,25·strength·w_g`, **TPDF splitmix64** par canal
    (`u1 + u2 − 1`, amplitude `strength·1,5/255·w_g`) haché sur les coordonnées **globales**
    `origin + (x, y)` fournies par `apply_buffer_at`, quantification 8 bits, alpha conservé.
  - `superResolution` : local non neutre (`is_neutral` vrai seulement pour `Serveur`) ;
    `apply_buffer_at` applique en place le prétraitement (débruitage léger optionnel +
    renforcement de luminance borné) sans changement de dimensions ; le moteur complet
    Lanczos-3/garde-fous est délégué à `apply_super_resolution`/`super_resolution_grid` ;
    `Serveur` = identité dans le réglage et refus `ServerUnavailable` à la délégation.
- **Contrat halo** : `AdjustmentOp::tile_halo()` renvoie 1/2 pour denoise (`Rapide`/`Qualité`),
  1 pour deband, 16/2 pour clarity, rayon borné 1..32 pour sharpen, 2 pour superResolution ;
  `apply_buffer_at(buffer, w, h, origin_x, origin_y)` est testé manuellement sur `deband`
  (tuile intérieure 16×12 + halo 1, origine (7,5), égalité exacte au plein buffer).
- **Limite critique non branchée** : `render.rs` (calques `NodeKind::Adjustment`) appelle
  encore `op.apply_buffer(&mut adjusted, TILE_SIZE, TILE_SIZE)` sur chaque tuile locale, sans
  étendre de `tile_halo()` ni appeler `apply_buffer_at`. Les tests `m8_adjustments` ne passent
  pas par le renderer. En rendu multi-tuiles, les calques de réglage spatiaux peuvent donc
  produire des coutures et un tramage `deband` répété par tuile.
- **Utilitaires historiques conservés** : `auto_retouch::denoise_grid` (bilatéral RVB 3×3) et
  `deband_grid` (boîte 5×5 + tramage triangulaire) restent présents et testés
  (`m8_auto_retouch.rs`), et sont les seuls mesurés par `m8_bench` (`auto/denoise_grid`,
  `auto/deband_grid`) ; `denoise_rtc08_grid` (bilatéral 3×3 YCbCr) reste utilisé par
  `super_resolution_grid`. À ne pas confondre avec les opérateurs M5 réécrits.
- **Vérifications** : `m8_adjustments.rs` 10 tests verts ; `pixelity-core/tests/adjustments.rs`
  24 tests (M5) verts ; `m8_auto_retouch.rs` 16 verts ; aucun golden PNG. Voir `docs/M8.md`
  §3, §4.1, §4.5, §4.6.

## Différences assumées

- Les formules (opposants Rec. 709, noyaux bilatéraux, dépendance de `σ_r` à `detail`, lissage
  3×3 + TPDF haché par coordonnées) sont **définies par nous** : le guide public décrit les
  contrôles et l'effet attendu, pas les équations.
- La qualité du débruitage classique reste inférieure à un modèle IA sur les bruits complexes
  ou structurés ; c'est assumé en M8 et l'option `IA locale` est conservée pour le branchement
  M11 (port `pixelity-ml` optionnel, repli intégral sur `Qualité`).
- Le débanding M8 combine un lissage doux des zones plates et un tramage TPDF déterministe ;
  il ne restaure pas une profondeur 16 bits réelle (le stockage interne reste `f32` mais les
  tuiles/export sont RGBA8 sRGB), et le tramage est volontairement reproductible (hachage de
  coordonnées) plutôt que basé sur un bruit aléatoire par session.
- Les réglages M5 existaient déjà dans `adjustments.rs` (DESCRIPTEURS + formules M5) : M8
  formalise et complète ces opérateurs classiques comme référence déterministe et fallback
  officiel de M11 ; aucune régression des goldens M5 n'est admise.
- Aucun modèle, poids ou jeu de données n'est embarqué ou téléchargé en M8.

## Adaptations Android

- `denoise` et `deband` sont accessibles dans le panneau Réglages/Effets existant (descripteurs
  du catalogue M1) avec sliders tactiles et cibles ≥ 48 dp ; le choix `engine` affiche une
  mention discrète « IA locale disponible après téléchargement (M11) — repli qualité classique »
  sans bloquer l'utilisation hors ligne.
- Calcul sur le thread de travail Rust ; preview par tuiles/échelle réduite si nécessaire avec
  les mêmes formules ; indicateur discret si > 200 ms ; undo immédiat ; mode tablette/landscape
  inchangé ; TalkBack annonce les valeurs et le moteur effectif.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-15 | M8 | Fiche rédigée, implémentation en cours | `docs/analysis/specs/M8/RTC-08-09-debruitage-debanding.md`, [ADR-0033](../../../adr/0033-retouche-classique-m8-et-effets.md), `core/pixelity-core/src/adjustments.rs` (opérateurs M5 existants à aligner/valider en M8), `core/pixelity-core/src/retouch.rs` (socle M8). |
| 2026-12-16 | Audit après fusion (`bc51d9a`) | Opérateurs M5 réécrits conformes (denoise bilatéral Rapide/Qualité/IA locale, deband Sobel+TPDF global, superResolution non neutre) ; contrat halo testé manuellement mais non branché dans render.rs | `m8_adjustments.rs` 10 verts, `adjustments.rs` 24 verts, `m8_auto_retouch.rs` 16 verts ; limites : rendu multi-tuiles des calques de réglage sans halo/origine, utilitaires legacy encore mesurés par le benchmark, pas de golden PNG. Voir `docs/M8.md` §3, §4.1, §4.5, §4.6. |
