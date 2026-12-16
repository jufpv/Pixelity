# RTC-05 / RTC-07 — Estompe (smudge) et déformation locale (warp / reshape)

- Statut : spécifié — implémentation vérifiée localement, avec écarts de profil/sémantique (audit 2026-12-16, base bc51d9a)
- Domaine : retouche
- Cible : V2
- Jalon : M8

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:smudge — https://support.apple.com/guide/pixelmator-pro/pix42f1fe0a7/mac | 2026-12-15 | Guide v5.0 : outil d'estompe qui étale et mélange les pixels le long du geste, avec taille, force et option de peinture avec la couleur des doigts/avant-plan (reformulé). |
| SRC-02 | G:reshape — https://support.apple.com/guide/pixelmator-pro/pixab55580d5/mac | 2026-12-15 | Guide v5.0 : déformation locale de formes/calques par pinceaux de déplacement, contraction/expansion et rotation (reformulé). |
| SRC-03 | G:warp — https://support.apple.com/guide/pixelmator-pro/md49514rvgv2/mac | 2026-12-15 | Guide v5.0 : outil de déformation (warp) par pinceau avec taille, force et sens de déformation (pousser, tirer, contracter, expanser, tourner) (reformulé). |
| SRC-04 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-15 | Outil `smudge` (« Estompe », raccourci R, groupe Retouche) : `size` 1..300 px (défaut 50), `strength` 0..1 (défaut 0,5), `finger` « Peindre avec les doigts » bascule (défaut 1). Outil `warp` (« Déformation », raccourci R, groupe Retouche) : `size` 10..500 px (défaut 150), `strength` 0..1 (défaut 0,5), `mode` « Sens » choix `Pousser`/`Tirer`/`Contracter`/`Expanser`/`Tourner` (défaut `Pousser`). |
| SRC-05 | `docs/FEATURES.md` §7 (RTC-05, RTC-07), `docs/PLAN.md` §5 (M8), `docs/ARCHITECTURE.md` §3.1, §3.3 | 2026-12-15 | Estompe et warp sont V2, retouche classique déterministe sans ML ; historique par geste (ADR-0017), moteur de pinceau/transactions (ADR-0020), tuiles 256² et composition linéaire prémultipliée. |
| SRC-06 | `core/imagin-core/src/retouch.rs`, ADR-0033, ADR-0017, ADR-0020 | 2026-12-15 | Socle `imagin-core::retouch` en cours ; décision M8 : opérations classiques CPU pures, réversibles par snapshot COW, une entrée d'historique par geste, aucun modèle IA. |
| SRC-07 | Concepts publics d'estompe par tampon porté, de champ de déplacement et d'échantillonnage bilinéaire inverse | 2026-12-15 | Outils classiques de peinture/déformation ; formules et champs définis par nous, aucune implémentation tierce copiée. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Étaler ou mélanger localement des pixels le long d'un geste (estompe), ou déformer localement
le contenu d'un calque raster par pinceau (pousser, tirer, contracter, expanser, tourner) pour
corriger une silhouette ou un détail, sans outil vectoriel ni modèle IA.

## Comportement attendu

- Entrées : calque raster actif (ou calque portant le contenu), geste tactile en coordonnées
  document, paramètres du catalogue, sélection active éventuelle ; pour l'estompe avec
  `finger = 1`, couleur d'avant-plan courante `Rgba8` de l'application. Un calque verrouillé,
  absent ou non raster est refusé sans mutation.
- Sorties : pixels du calque actif modifiés dans l'empreinte du geste (∩ sélection) pour
  l'estompe ; pour le warp, contenu rééchantillonné dans la zone affectée (union des stamps)
  avec déplacement local, alpha rééchantillonné en prémultiplié. Les pixels hors empreinte sont
  strictement inchangés.
- Non destructif : non pour les pixels du calque actif, mais réversible exactement par snapshot
  COW/undo ; **une seule entrée d'historique par trait** (« Estompe — <nom> », « Déformation —
  <nom> »), aucune entrée intermédiaire par stamp. Pour le warp, aucun état intermédiaire n'est
  écrit dans les tuiles avant la fin du geste (champ de déplacement accumulé en mémoire puis
  appliqué une fois), ce qui garantit un résultat indépendant de la fréquence d'échantillonnage
  des événements pointeur.
- Interaction avec : sélection (borne la destination modifiée), masque de calque (inchangé,
  appliqué à la composition), verrouillage (refus), historique (geste coalescé), preview/final
  (même champ/flux, même résultat), recadrage/zoom (coordonnées document, seuils en pixels
  document).

## Paramètres

### Contrôles du catalogue

| Outil | Contrôles | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `smudge` (RTC-05) | `size`, `strength`, `finger` | 1..300 px ; 0..1 ; 0/1 | 50 px ; 0,5 ; 1 | `finger = 1` : peint avec la couleur d'avant-plan en étalant/ramenant les pixels ; `finger = 0` : prélève et étale les couleurs de l'image. |
| `warp` (RTC-07) | `size`, `strength`, `mode` | 10..500 px ; 0..1 ; `Pousser`/`Tirer`/`Contracter`/`Expanser`/`Tourner` | 150 px ; 0,5 ; `Pousser` | Sens de déformation appliqué par chaque stamp. |

### Paramètres internes (définis par nous)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| Espacement des stamps | flottant | 0,02..0,25 | 0,10 | Fraction de `size` ; pas constant sur la polyligne (même règle pour smudge et warp). |
| Profil radial | flottant | fixe | doux | `w(d) = (1 − smoothstep(0,1,d/R))^2`, `R = size/2` ; nul à `d ≥ R`. |
| Taux de prélèvement de l'estompe | flottant | fixe | `0,5·strength` (`finger=0`) / `0,25·strength` (`finger=1`) | Part de la couleur échantillonnée intégrée au tampon porté à chaque stamp. |
| Facteur radial max (contracter/expanser) | flottant | fixe | 0,5 | Déplacement radial relatif maximal au centre à `strength = 1`. |
| Angle max (tourner) | flottant | fixe | 90° | Rotation maximale au centre à `strength = 1` ; signe dérivé du sens du geste (voir algorithme). |
| Itérations de mapping inverse | entier | 1..4 | 2 | Point fixe pour le warp ; borné pour un coût constant. |

## Algorithme de référence

Défini par nous, déterministe, en espace de travail linéaire prémultiplié `f32` (décodage
RGBA8 sRGB, écriture RGBA8 sRGB avec arrondi déterministe). Aucun aléa, aucune horloge, aucun
accès réseau/ML. Un trait est découpé en stamps réguliers le long de la polyligne ; l'ordre des
stamps est l'ordre du geste. Une entrée d'historique unique à la fin du trait ; seules les
tuiles 256² intersectant l'empreinte sont invalidées.

### RTC-05 — Estompe (`smudge`)

1. **Initialisation.** Au premier stamp centré en `c_0`, prélever la couleur du tampon de
   travail (calque actif ou composite selon la sémantique retenue, par défaut calque actif) en
   `c_0` par échantillonnage bilinéaire prémultiplié. Si `finger = 1`, initialiser le tampon
   porté `T` avec la couleur d'avant-plan courante `(r, g, b, a)` (convertie en linéaire
   prémultiplié ; alpha = alpha de la couleur d'avant-plan, généralement 1) ; sinon
   `T = échantillon(c_0)`. `T` est conservé entre les stamps du même trait.
2. **Stamp.** Pour chaque stamp centré en `c` (stamp suivant de la polyligne, y compris les
   stamps intermédiaires à pas constant pour un geste rapide) :
   - lire `S = échantillon_bilinéaire(tampon_courant, c)` (le tampon évolue au fil du trait,
     ce qui produit l'étalement) ;
   - mettre à jour le tampon porté : `T ← lerp(T, S, κ)` avec
     `κ = 0,5·strength` si `finger = 0`, `κ = 0,25·strength` si `finger = 1` (mélange
     prémultiplié, écrêté `[0,1]` par canal) ;
   - pour chaque pixel `p` du disque de rayon `R` autour de `c` (∩ sélection), la couverture
     `k = strength·w(‖p−c‖/R)` (bornée `[0,1]`) dépose le tampon porté :
     `dst(p) ← lerp(dst(p), T, k)` en prémultiplié ; la couleur droite et l'alpha suivent le
     mélange prémultiplié (si `finger = 1` et `T` opaque, l'alpha augmente localement, ce qui
     correspond à peindre avec la couleur d'avant-plan ; si `finger = 0`, l'alpha est mélangé
     de la même manière que les couleurs).
   - Les stamps sont appliqués séquentiellement : le résultat dépend de l'ordre du geste, pas
     de la vitesse de lecture des événements (le pas de stamp est fixe).
3. **Fin de trait.** Écrire les tuiles touchées, pousser une seule entrée d'historique avec le
   snapshot COW avant/après, libérer `T`. `strength = 0` ou `size` nul → no-op exact sans
   mutation.

### RTC-07 — Déformation locale (`warp` / `reshape`)

4. **Champ de déplacement du trait.** Accumuler en mémoire dans l'emprise du trait un champ
   `D(p) = (dx, dy)` initialisé à zéro (coordonnées document, unités pixels). Pour chaque
   stamp centré en `c`, soit `Δ = c − c_précédent` le déplacement du pointeur entre stamps
   (pour le premier stamp, `Δ = 0`) et `w_p = strength·w(‖p−c‖/R)` le poids radial. Selon
   `mode` :
   - `Pousser` : `D(p) += Δ · w_p` (le contenu est entraîné dans le sens du geste) ;
   - `Tirer` : `D(p) −= Δ · w_p` (le contenu est entraîné dans le sens inverse du geste, vers
     l'origine du trait) ;
   - `Contracter` : `D(p) −= (p − c) · 0,5 · w_p` (le contenu est ramené vers le centre du
     pinceau) ;
   - `Expanser` : `D(p) += (p − c) · 0,5 · w_p` (le contenu est écarté du centre) ;
   - `Tourner` : rotation locale autour de `c` d'angle
     `θ = signe(Δx)·(π/2)·w_p` si `|Δx| > 1e-3`, sinon `θ = +90°·w_p` ; le déplacement
     tangent est `Δp = R_θ(p − c) − (p − c)`, soit `D(p) += Δp`. Le signe suit le mouvement
     horizontal du geste (propre, déterministe) ; un geste vertical applique le sens positif
     défini ci-dessus.
   Les additions sont vectorielles ; le champ est borné implicitement par l'emprise et la
   force (pas de débordement numérique : coordonnées finies, `w_p ∈ [0,1]`, `|Δ|` borné par la
   taille de l'image par clamp).
5. **Application unique en fin de trait.** Déterminer la boîte englobante de l'emprise des
   stamps (élargie de la norme maximale du déplacement pour inclure les pixels destination
   concernés), la borner au calque/document. Pour chaque pixel destination `q` de cette zone
   (∩ sélection), calculer le point source par **mapping inverse avec point fixe** :
   `p_0 = q`, `p_{k+1} = q − D(p_k)` pour `k = 0..1` (2 itérations, `D` évalué par
   interpolation bilinéaire du champ ; hors champ `D = 0`). Échantillonner le tampon
   **instantané** du calque avant le trait en `p_final` (bilinéaire, prémultiplié, hors bornes
   = transparent). Si `p_final` est hors document, écrire `(0,0,0,0)` dans la zone déplacée
   (le contenu sort du canevas) ; les pixels source non couverts par une destination restent
   à leur place uniquement s'ils ne sont pas dans la zone rééchantillonnée, sinon le
   rééchantillonnage remplace la zone par le contenu démappé (pas de duplication ni de trous
   incohérents). Écrire couleur droite et alpha issus de l'échantillon prémultiplié ; borner
   `[0,1]`. Les pixels hors de la zone d'application restent exactement inchangés.
6. **Fin de trait.** Une entrée d'historique unique (« Déformation — <nom> »), snapshot COW,
   invalidation des seules tuiles de la zone. `strength = 0` ou geste nul → no-op. Un nouveau
   trait repart d'un champ `D` nul et d'un nouvel instantané du calque courant.

## Cas limites

- Calque verrouillé/absent/non raster : refus sans mutation ; aucune entrée d'historique.
- Geste d'un seul point (tap sans déplacement) : smudge applique un stamp unique (dépôt du
  tampon porté) ; warp avec `Δ = 0` n'a d'effet que pour `Contracter`/`Expanser`/`Tourner`
  (un stamp radial/tangentiel centré produit une déformation locale), `Pousser`/`Tirer` sont
  des no-op exacts.
- `strength = 0` ou `size` nul : identité exacte, aucune écriture de tuile.
- Pixel transparent : smudge mélange l'alpha en prémultiplié ; `finger = 1` avec avant-plan
  opaque peut rendre un pixel opaque localement (comportement attendu de peinture) ;
  `finger = 0` sur calque transparent reste transparent (prélèvement nul).
- Bord du document : warp peut faire sortir du contenu (pixels destination écrêtés à la zone
  du document, source hors bornes = transparent) ; aucun accès hors tableau, pas de panique.
- Champ de déplacement non inversible localement (forte contraction/rotation) : le mapping
  inverse à 2 itérations peut produire un léger repli ; bornage de `strength`, de `w_p` et du
  pas de stamp limite l'effet ; aucun NaN/division par zéro (si `R` très petit, `R = max(size/2, 0,5)`).
- Très grand pinceau (500 px) ou long trait sur 12 MP : seul le champ de l'emprise est
  alloué ; budget mémoire borné ; warp appliqué une seule fois en fin de geste (coût
  proportionnel à la zone, pas au nombre de stamps).
- Sélection active : seules les destinations dans la sélection sont modifiées ; le champ est
  calculé sur l'emprise complète pour éviter les discontinuités de bord.
- Undo/redo : restaure exactement les tuiles (couleur et alpha) ; aucun état de tampon porté
  ou de champ ne fuit entre traits.

## Critères d'acceptation

- [x] Déterminisme : mêmes entrées + même polyligne discrétisée (pas fixe) → tuiles identiques
      octet pour octet ; résultat indépendant de la cadence des événements pointeur pour un
      même tracé géométrique ; aucun RNG/horloge.
      **Vérifié** : `determinisme_et_base_immuable_pour_tous_les_outils` et
      `cadre_pointeur_et_couverture_maximale_sans_double_effet` (comparaison tracé direct vs
      subdivisé pour les 9 outils, dont smudge et warp) ; aucun aléa dans le module.
- [ ] Smudge `finger = 0` : sur une mire à bandes verticales, un trait horizontal étale les
      couleurs dans le sens du geste (la couleur rencontrée se propage au-delà de la bande),
      avec continuité et sans bord net ; `finger = 1` dépose la couleur d'avant-plan choisie
      le long du trait, avec bord doux ; `strength` croissant augmente l'étalement de façon
      monotone ; alpha correct sur calque transparent.
      **Partiel** : étalement rouge→bleu testé (`smudge_etale_la_couleur_le_long_du_trait`),
      tabliers alpha/avant-plan transparent et bords hors rayon testés ; `finger = 1`
      initialise le tampon à l'avant-plan puis le mélange au prélèvement (`κ = 0,25·strength`),
      pas de dépôt pur ; monotonie de `strength` non mesurée.
- [ ] Warp : sur une grille synthétique, `Pousser` déplace les lignes dans le sens du geste,
      `Tirer` dans le sens opposé, `Contracter` rapproche les points du centre (aire locale
      réduite), `Expanser` les écarte, `Tourner` fait tourner la grille autour du centre dans
      le sens attendu ; hors empreinte, pixels exactement inchangés ; pas de NaN ; conservation
      de l'alpha en prémultiplié (un pixel opaque reste opaque hors zone de bord).
      **Partiel vérifié** : `warp_modes_deforment_dans_la_bonne_direction` couvre les 5 modes,
      toutes les directions attendues, `warp_champ_accumule_applique_une_fois_en_fin_de_trait`
      couvre le champ différé, les taps no-op/actifs et l'alpha opaque ; coins hors rayon
      inchangés et absence de panique testés ; pas de test d'aire locale ni de NaN explicite.
- [ ] Profil radial : effet nul hors de `size/2`, maximal au centre, décroissant de façon
      monotone ; `strength = 0` identité pixel-exacte.
      **Partiel** : hors rayon exact et `strength = 0` no-op testés pour les 9 outils ; profil
      réel = cœur `hardness` (défaut 0,5) + smoothstep + `pressure_scale`, pas
      `(1 − smoothstep)^2` ; décroissance monotone non testée.
- [ ] Une seule entrée d'historique par trait pour smudge et warp ; undo/redo exacts ; refus
      sur calque verrouillé ; seules les tuiles touchées sont invalidées.
      **Partiel vérifié** : une entrée + undo/redo exacts, annulation sans trace et refus
      verrouillé/masqué/non raster testés côté session (`imagin-app/tests/m8_retouch.rs`) ;
      l'invalidation ciblée des tuiles n'est pas mesurée séparément.
- [ ] Performance : smudge d'un trait ≤ 2 s sur 12 MP (mise à jour par frame de geste fluide
      sur les tuiles visibles) ; warp d'un trait ≤ 2 s sur 12 MP, application unique bornée à
      l'emprise ; aucun calcul d'image en Flutter.
      **Partiel** : benchmark hôte d'un trait de 2 000 px sur 12 MP : smudge **19,1 ms**,
      warp **59,4 ms** (médianes, campagne du 2026-12-16) ; mode `Tourner` (trigonométrie par
      pixel), grands pinceaux, frame interactive et Android non mesurés. Aucun calcul d'image
      en Dart (gestes streamés au cœur).
- [x] Aucune dépendance ML ; aucun libellé de marque ; options UI conformes au catalogue.
      **Vérifié** : aucune dépendance ML ; `ui/test/m8_retouch_tools_test.dart` couvre les
      contrôles de smudge et warp (dont les 5 modes) ; libellés génériques.

## Écarts constatés lors de l'audit (2026-12-16, base `bc51d9a`)

- **Smudge** : `finger = true` initialise le tampon porté avec la couleur d'avant-plan puis le
  met à jour par `T ← lerp(T, S, 0,25·strength)` ; le dépôt utilise
  `strength·couverture·sélection·pressure_scale` en mélange prémultiplié. Ce n'est pas un
  dépôt pur de couleur d'avant-plan ; `finger = false` prélève le calque cible courant et
  étale aussi l'alpha (tests transparent/bande).
- **Warp** : conforme au principe du champ accumulé puis appliqué une fois au `finish`
  (2 itérations de mapping inverse, bilinéaire prémultiplié, hors bornes transparent), 5 modes
  testés ; le profil passe par `falloff` avec `hardness` (défaut session 0,5) et
  `pressure_scale`.
- **Historique/undo** : vérifié côté session et acteur (une entrée par geste, libellés
  « Estompe »/« Déformation », undo/redo exacts, cancel sans trace, refus calque
  verrouillé/masqué/non raster, lot acteur coalescé). Pas de test d'invalidation de tuiles.
- **Performance** : campagne du 2026-12-16 : smudge 19,1 ms et warp 59,4 ms pour un trait de
  2 000 px sur 12 MP (hôte) ; mode `Tourner`, grands pinceaux, frame interactive et Android
  non mesurés.
- **Vérifications** : `core/tests/m8_retouch.rs` 26, `imagin-app/tests/m8_retouch.rs` 4,
  Flutter retouche 11. Voir `docs/M8.md` §3, §4.2, §4.6.

## Différences assumées

- Les équations sont **définies par nous** (tampon porté, taux de prélèvement, champ de
  déplacement, facteurs radiaux, mapping inverse à point fixe) : la documentation publique
  décrit les outils et contrôles, pas les formules.
- Le warp M8 applique le champ **en fin de geste** (pas de mise à jour interactive des tuiles
  pendant le glissement au-delà d'un aperçu/indicateur) afin d'obtenir un résultat stable,
  réversible et indépendant de la vitesse ; un aperçu léger ou un re-rendu par frame pourra
  être ajouté sans changer le résultat final.
- La sémantique exacte de `finger` et des modes `Pousser`/`Tirer` est précisée ci-dessus ;
  elle peut différer par des détails de direction ou d'intensité de la référence.
- Le warp est une transformation locale raster (non vectorielle) ; il ne déforme pas les
  formes vectorielles ni le texte (non rasterisés) et n'ajoute pas de maillage persistant :
  le résultat est écrit dans les pixels du calque, réversible par undo.
- Aucun contrôle `hardness`, pression stylet ou inclinaison n'est exposé pour ces deux outils
  dans le catalogue M8 ; les profils sont fixés doux.

## Adaptations Android

- Options dans le volet du pinceau (panneau unique à droite, ADR-0014) : taille, force,
  bascule `finger` ou « Sens » (5 segments tactiles) avec cibles ≥ 48 dp ; appui = stamp,
  glissement = trait ; un appui long sur le canevas n'est pas requis.
- Pour le warp, un indicateur discret signale la fin d'application en cas de traitement > 200 ms ;
  le champ est calculé sur le thread de travail Rust, l'UI reste réactive ; undo immédiat.
  TalkBack annonce le mode de déformation et la force ; mode tablette identique.
- Aucun geste propriétaire ni libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-15 | M8 | Fiche rédigée, implémentation en cours | `docs/analysis/specs/M8/RTC-05-07-estompe-deformation.md`, [ADR-0033](../../../adr/0033-retouche-classique-m8-et-effets.md), `core/imagin-core/src/retouch.rs` (socle M8). |
| 2026-12-16 | Audit après fusion (`bc51d9a`) | Déterminisme/modes warp/alpha/historique vérifiés ; benchmark hôte smudge 19,1 ms / warp 59,4 ms (trait 2 000 px, 12 MP) ; Tourner/frame/Android non mesurés | `m8_retouch.rs` 26 verts, `imagin-app/tests/m8_retouch.rs` 4 verts, Flutter retouche 11 verts, `docs/benchmarks/M8-cpu.md` ; voir `docs/M8.md` §3, §4.2, §4.6. |
