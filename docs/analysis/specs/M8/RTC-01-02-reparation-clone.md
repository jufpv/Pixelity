# RTC-01 / RTC-02 — Réparation et tampon de clonage

- Statut : spécifié — cœur PatchMatch/clone étendu vérifié ; transmission session/UI source-aligned-sampleAll incomplète (audit 2026-12-16, base bc51d9a)
- Domaine : retouche
- Cible : V1
- Jalon : M8

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:repair — https://support.apple.com/guide/pixelmator-pro/pixc5f9d789e/mac | 2026-12-15 | Guide v5.0 : outil de réparation avec modes de retouche/suppression d'objet et correcteur ; réparation par échantillonnage du voisinage, tampon de clonage avec source choisie par l'utilisateur, alignement et échantillonnage des calques (reformulé). |
| SRC-02 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-15 | Outil `repair` (« Réparation », groupe Retouche, raccourci J) : `size` 1..300 px (défaut 48), `mode` choix `Objet`/`Réparation`/`Correcteur`, `sampleAll` bascule (défaut 0). Outil `clone` (« Tampon de clonage », groupe Peinture, raccourci S) : `size` 1..300 px (défaut 50), `hardness` 0..1 (défaut 0,5), `aligned` bascule (défaut 1), `sampleAll` bascule (défaut 0). |
| SRC-03 | `docs/FEATURES.md` §7 (RTC-01, RTC-02), `docs/PLAN.md` §5 (M8), `docs/ARCHITECTURE.md` §3.1, §3.3 | 2026-12-15 | RTC-01 réparation d'objet (V1, approche PatchMatch) ; RTC-02 clonage aligné/non aligné (V1) ; retouche classique déterministe sans ML en M8 ; non destructif par défaut, historique COW et gestes coalescés (ADR-0017, ADR-0020). |
| SRC-04 | `core/pixelity-core/src/retouch.rs`, `core/pixelity-core/src/lib.rs` | 2026-12-15 | Module pur `pixelity-core::retouch` prévu pour les opérateurs de retouche M8 (socle en cours d'implémentation) ; aucune dépendance à l'OS, au temps, au GPU ou à une bibliothèque ML. |
| SRC-05 | ADR-0033, ADR-0017, ADR-0020, ADR-0019 | 2026-12-15 | Décision M8 : algorithmes classiques déterministes CPU dans le cœur pur + assets par tuiles ; opérations de retouche réversibles par instantané COW, une entrée d'historique par geste ; sélection/masque en tuiles. |
| SRC-06 | Documentation publique de l'algorithme PatchMatch (Barnes et al., 2009) et des filtres bilatéraux/guidés | 2026-12-15 | Concepts publics de recherche de plus proches voisins par propagation et recherche aléatoire contrôlée, vote de patchs, correction de couleur par diffusion de bord ; aucune implémentation tierce copiée. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Supprimer un objet ou un défaut localisé en le remplaçant par une texture cohérente avec son
environnement immédiat (réparation), ou copier explicitement une zone de l'image vers une autre
avec un dégradé de bord contrôlable (clonage), sans modèle IA ni dépendance externe.

## Comportement attendu

- Entrées : calque raster actif (ou composite de tous les calques visibles si `sampleAll = 1`),
  geste de peinture ou sélection formant un masque de traitement `M` en coordonnées document,
  position source `S` pour le clone, paramètres du catalogue. Un calque verrouillé, absent ou non
  raster (sans contenu raster modifiable) est refusé sans mutation.
- Sorties : pixels du calque actif mis à jour uniquement dans `M` (réparation) ou dans l'empreinte
  du trait (clone) ; alpha du calque préservé pour la réparation ; le clone écrit couleur et alpha
  de la source selon la couverture du pinceau. Aucun autre calque n'est modifié.
- Non destructif : non pour les pixels du calque actif (retouche raster), mais **réversible
  exactement** par snapshot COW/undo ; une seule entrée d'historique par trait ou par réparation
  (« Réparation — <nom> », « Clonage — <nom> »). Travailler sur un calque dupliqué est recommandé
  et laissé à l'utilisateur ; aucun écrasement de l'original hors du calque choisi.
- Interaction avec : sélection active (le traitement est restreint à `sélection ∩ M`), masque de
  calque (non modifié, appliqué à la composition), verrouillage, visibilité des calques pour
  `sampleAll`, historique (coalescence des stamps d'un même trait ; `begin_gesture` /
  `update_gesture`, une entrée finale), preview/final (même opérateur, même résultat),
  redimensionnement/recadrage (coordonnées document, tuiles 256²).

## Paramètres

### Outil `repair` (RTC-01)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `size` | curseur | 1..300 | 48 | 1 | px | Diamètre du pinceau ; masque `M` = union des disques des stamps du trait. |
| `mode` | choix | `Objet`, `Réparation`, `Correcteur` | `Réparation` | — | — | `Objet` : remplissage depuis un anneau de contexte élargi ; `Réparation` : continuation locale de texture ; `Correcteur` : texture synthétisée + raccord colorimétrique au bord. |
| `sampleAll` | bascule | 0 / 1 | 0 | — | — | 1 = analyser le composite visible (lecture seule) et écrire le résultat dans le calque actif ; 0 = analyser le calque actif seul. |

### Outil `clone` (RTC-02)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `size` | curseur | 1..300 | 50 | 1 | px | Diamètre du pinceau. |
| `hardness` | curseur | 0..1 | 0,5 | 0,01 | — | Rayon de cœur plein = `hardness · R` ; transition douce `smoothstep` jusqu'à `R`. |
| `aligned` | bascule | 0 / 1 | 1 | — | — | 1 : le vecteur source→destination fixé au premier appui reste constant pendant le trait et entre traits tant que la source n'est pas redéfinie ; 0 : la source est ré-ancrée à chaque nouveau trait. |
| `sampleAll` | bascule | 0 / 1 | 0 | — | — | 1 = échantillonner le composite visible ; 0 = le calque actif seul. |

### Paramètres internes (définis par nous)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| Taille de patch (PatchMatch) | entier | 3..15 | 7 | Fenêtre carrée `7×7` centrée sur chaque pixel de `M`. |
| Itérations PatchMatch | entier | 1..10 | 5 | Propagation + recherche aléatoire déterministe ; ordre de balayage alterné. |
| Niveaux de pyramide | entier | 1..4 | 3 si `max(bw,bh) > 64`, sinon 1 | Grossier → fin pour les grandes zones ; borné par la taille de l'image. |
| Marge de contexte | entier | 16..192 | `clamp(ceil(0.5·max(bw,bh)), 32, 128)` | ROI = boîte de `M` élargie de la marge, bornée à l'image ; source et patches candidats restreints à la ROI. |
| Rayon de recherche initial | entier | 8..256 | `min(256, max(bw,bh))` | Décroissance par `2^itération` dans la recherche aléatoire. |
| Espacement des stamps | flottant | 0,02..0,25 | 0,10 | Fraction de `size` ; stamps sur la polyligne du geste à pas constant. |
| Opacité de trait | flottant | fixe | 1 | Pas de contrôle dans le catalogue M8. |

## Algorithme de référence

Défini par nous, déterministe, sans aléa global, sans modèle IA. Les échantillonnages et votes
s'effectuent en espace de travail linéaire prémultiplié `f32` (conversion depuis RGBA8 sRGB du
calque ou du composite, ADR-0003/0022) puis sont reconverties en RGBA8 sRGB à l'écriture des
tuiles concernées. Toutes les égalités de score sont départagées par l'ordre lexicographique
`(score, dy, dx, y, x)` : deux exécutions sur les mêmes entrées produisent les mêmes octets.

### RTC-01 — Réparation par PatchMatch local déterministe

1. **Masque et ROI.** Construire `M` par union des stamps du trait (ou de la sélection) ; si `M`
   est vide, no-op sans entrée d'historique. Calculer la boîte englobante `bw×bh`, la ROI élargie
   de la marge de contexte et bornée au document. Extraire le tampon ROI (calque ou composite
   selon `sampleAll`). Les pixels hors du calque source sont traités comme transparents.
2. **Pyramide.** Si la pyramide comporte `L > 1` niveaux, réduire par moyenne 2×2
   (prémultipliée) et réduire `M` par majorité (un pixel grossier est masqué si ≥ 1 pixel fin
   l'est). Le niveau le plus grossier initialise les décalages.
3. **Initialisation déterministe.** Pour chaque pixel de la ROI, un décalage candidat
   `d = (dy, dx)` est tiré par hachage entier stable `hash(x, y, niveau, 0)` (mélange
   splitmix64 sans état global) dans la ROI, en rejetant les candidats dont le patch source
   recouvre `M` ; en cas d'échec après 16 tirages, prendre le premier décalage hors `M` en
   balayage ligne par ligne. Aucune graine temporelle.
4. **Score de patch.** Pour un pixel cible `p ∉ M` et un candidat `q = p + d`, comparer les
   patches `P(p)` et `P(q)` sur les pixels **connus** (hors `M`) : SSD pondéré par l'alpha
   (`w = min(α_p, α_q)`) des couleurs linéaires prémultipliées, normalisé par la somme des poids
   (`score = Σ w·‖c_p − c_q‖² / max(Σ w, ε)`). Un patch source dont le centre ou le patch
   recouvre `M` est interdit. Les pixels cibles dans `M` ne contribuent pas au score.
5. **Propagation et recherche.** À chaque itération, balayer la ROI en ordre avant (itérations
   paires) ou arrière (impaires) ; pour chaque pixel hors `M`, tester les décalages des voisins
   gauche/droite ou haut/bas selon le sens du balayage, puis une recherche aléatoire à rayon
   décroissant `r_k = max(1, R / 2^k)` avec candidats `q ± (hash(x,y,it,k) mod r_k)` (bornés à
   la ROI), conserver le meilleur score strictement inférieur (tie-break lexicographique).
   Parallélisme éventuel par bandes disjointes uniquement si la réduction reste déterministe ;
   à défaut, exécution séquentielle bornée à la ROI.
6. **Vote et écriture.** Pour chaque pixel `p ∈ M`, moyenner les couleurs des patches sources
   votants qui le couvrent (patch centré en `p'` avec `p' + d(p')` source, poids uniforme 1,
   accumulation en ordre ligne par ligne pour un résultat déterministe) ; si aucun vote, garder
   le pixel d'origine. Écrire uniquement les pixels de `M` dans le calque actif. Les bords de
   `M` peuvent être adoucis par une rampe de 1 px dérivée de la distance au bord du masque
   (définie par nous) pour éviter une couture dure.
7. **Variantes de mode.**
   - `Objet` : même PatchMatch avec ROI élargie (`marge × 1,5`, plafonnée à 192 px) et priorité
     aux patches dont la distance au bord de `M` est la plus grande (pénalité de score
     `λ·1/(1 + distance_bord)`), afin de privilégier un fond homogène.
   - `Réparation` : PatchMatch standard ci-dessus, contexte immédiat.
   - `Correcteur` : synthétiser la texture par PatchMatch sur la composante haute fréquence
     `H = x − G_σ(x)` (flou gaussien séparable, `σ = 4 px`, bords clamp), puis reconstruire la
     composante basse fréquence dans `M` par interpolation harmonique bornée depuis le bord
     (diffusion de Laplace par itérations de Gauss-Seidel déterministes, ordre ligne par ligne,
     nombre fixe d'itérations proportionnel à la taille de `M`, plafonné à 64) ; résultat
     `x' = LF_interpolée + H_synthétisée`, borné `[0,1]`, alpha du pixel d'origine conservé.
     Aucun solveur externe ni modèle.
8. **Historique et tuiles.** Une entrée d'historique par réparation (ou par trait) avec snapshot
   COW ; seules les tuiles 256² intersectant `M` sont invalidées/recalculées. Refus sans
   mutation si calque verrouillé, non raster ou absent.

### RTC-02 — Tampon de clonage

1. **Source.** L'utilisateur définit une source `S` (coordonnées document) par appui long ou
   sélection explicite (adaptation Android ci-dessous) ; le vecteur `Δ = S − D` est fixé au
   premier appui sur la destination `D` quand `aligned = 1`, ou à chaque début de trait quand
   `aligned = 0`. Si `S` est hors document, les stamps hors bornes sont ignorés (pas de
   panique, pas d'écriture hors document).
2. **Instantané d'échantillonnage.** Au début du trait, figer le tampon source (calque actif ou
   composite visible selon `sampleAll`) afin d'éviter tout effet de rétroaction (feedback) entre
   pixels clonés et pixels source. Le tampon est lu en linéaire prémultiplié.
3. **Couverture du pinceau.** Pour chaque stamp centré en `c` (pas d'espacement fixe le long du
   geste), la couverture d'un pixel à distance `d` est
   `k(d) = 1` si `d ≤ hardness·R`, sinon `smoothstep((R − d)/(R·(1 − hardness) + ε))` pour
   `hardness < 1`, et `0` au-delà de `R` ; `R = size/2`. Pour un trait, la couverture retenue par
   pixel est le maximum des couvertures des stamps du trait (pas d'accumulation multiple qui
   dépendrait de la vitesse).
4. **Composition.** Pour chaque pixel destination `p` couvert, `src = S + (p − D)` (ou `p + Δ`
   selon l'ancrage), échantillonné au plus proche voisin en coordonnées entières (pas de flou
   de rééchantillonnage pour un clone net ; les coordonnées fractionnaires éventuelles sont
   arrondies de façon déterministe `floor(x + 0.5)`). Mélange en prémultiplié :
   `dst' = (1 − k·α_src)·dst + (k·α_src)·src` puis écriture de la couleur droite et de l'alpha
   résultants ; si la destination est transparente, le résultat est la source atténuée par `k`.
   Restreindre à la sélection active si elle existe ; un masque de calque n'est pas modifié.
5. **Tuiles et historique.** Écrire les tuiles intersectant l'empreinte du trait ; une entrée
   d'historique par trait (`begin_gesture`/`update_gesture`/fin de geste), undo/redo exacts.
   Le tampon figé est libéré en fin de geste.

## Cas limites

- Calque verrouillé, absent, non raster ou hors document : refus sans mutation, aucune entrée
  d'historique.
- Masque `M` vide ou trait de longueur nulle : no-op ; un simple tap sur le clone pose un stamp
  unique (disque de rayon `size/2`) centré sur le point.
- Source de clone chevauchant la destination (clone de la zone sur elle-même) : grâce au tampon
  figé, le résultat est stable et ne s'auto-alimente pas ; un clone hors bornes est ignoré.
- Image 1×1, calque entièrement transparent, motifs répétitifs : PatchMatch reste borné à la
  ROI, aucun patch candidat valide → conservation des pixels d'origine, aucun NaN.
- Zone à réparer touchant le bord de l'image : la ROI est tronquée, les patches candidats
  restent dans l'image ; s'il n'existe aucun candidat, sortie = entrée (pas de crash).
- Très grande zone (`M` couvrant presque tout le document) : la ROI est plafonnée par la marge
  et le budget mémoire ; si la taille de ROI dépasse un seuil de sécurité (par défaut
  16 MP), la réparation est refusée avec un message discret plutôt qu'une explosion mémoire.
- Alpha partiel : les scores et votes pondèrent par l'alpha ; un pixel totalement transparent
  n'est pas utilisé comme preuve de couleur (poids nul).
- Sélection active : la réparation n'écrit que dans `sélection ∩ M` (le masque de réparation
  reste inchangé hors sélection) ; le clone est également rogné à la sélection.
- Undo/redo : restaure exactement les tuiles avant/après, y compris l'alpha ; aucune fuite du
  tampon figé ou des buffers ROI.

## Critères d'acceptation

- [x] Déterminisme strict : deux exécutions identiques (mêmes octets d'entrée, mêmes paramètres)
      produisent des tuiles identiques octet pour octet ; aucun recours à l'horloge, à un RNG
      global ou à un ordre de hachage non ordonné.
      **Vérifié** : `determinisme_et_base_immuable_pour_tous_les_outils`,
      `reparation_patchmatch_sur_degrade_sans_residu_ni_couture`,
      `repair_deterministe_rogne_par_la_selection_et_alpha_preserve`,
      `cadre_pointeur_et_couverture_maximale_sans_double_effet`.
- [ ] Réparation sur mires synthétiques : un disque/rectangle coloré posé sur un dégradé ou une
      texture périodique est remplacé par une zone sans résidu de la couleur d'origine, avec
      continuité de bord (écart moyen sur un anneau de 4 px autour de `M` ≤ 2 % de la dynamique
      locale) et conservation exacte des pixels hors `M`.
      **Partiel** : `reparation_patchmatch_sur_degrade_sans_residu_ni_couture` vérifie absence
      de résidu rouge au centre, alpha conservé, écart centre/voisin ≤ 40 niveaux, pixels hors
      empreinte strictement inchangés sur dégradé 96×96. **Reste** : pas de mesure chiffrée
      « écart moyen anneau 4 px ≤ 2 % » ni de mire à texture périodique.
- [ ] Modes : `Objet` privilégie le fond lointain sur un objet entouré d'un anneau de fond
      homogène ; `Correcteur` raccorde la luminance moyenne au bord (écart de luminance moyenne
      bord/zone ≤ 2 %) sans créer de teinte parasite.
      **Partiel vérifié** : `reparation_modes_objet_et_correcteur` montre `Objet` ≠
      `Réparation` (ROI élargie + pénalité de distance, fond lointain privilégié) et
      `Correcteur` sans teinte magenta (écart canaux ≤ 12) et proche du fond (≤ 25 niveaux) ;
      modes implémentés dans le cœur et transmis par `session.rs` (`repair_mode`). **Reste** :
      seuil exact 2 % non mesuré, pas de golden.
- [ ] Clone : `aligned = 1` conserve le même vecteur source pendant tout le trait ; `aligned = 0`
      ré-ancre au trait suivant ; `hardness` produit un bord net à 1 et progressif à 0 ;
      `sampleAll` échantillonne bien le composite visible sans modifier les autres calques ;
      `size` et les stamps couvrent exactement un disque de rayon `size/2` ; alpha correct sur
      calque transparent.
      **Partiel** : cœur vérifié par `clone_source_utilisateur_et_semantique_aligned`
      (`CloneSource::Delta`/`Point`, vecteur constant, `aligned=true` conservé sur nouveaux
      gestes de la même instance, `aligned=false` ré-ancré, source hors document sans effet),
      `clone_et_reparation_sample_all_lisent_le_composite_sans_le_modifier` (composite lu en
      lecture seule) et tests alpha/hardness. **Reste** : `session.rs` ne transmet ni
      `.with_clone_source(...)` ni `.with_sample_source(...)` et recrée `RetouchStroke` à chaque
      geste : source explicite, `aligned` inter-gestes et `sampleAll` ne sont pas effectifs
      depuis l'UI/FFI ; pas de sélection de source UI ; pas de test session associé.
- [ ] Pixels hors masque/empreinte inchangés (comparaison exacte) ; seules les tuiles touchées
      sont invalidées ; une seule entrée d'historique par trait/réparation ; undo/redo exacts ;
      refus sur calque verrouillé.
      **Partiel vérifié** : hors empreinte/rayon inchangé, sélection rognante, une entrée,
      undo/redo exacts, annulation sans trace, refus calque verrouillé/masqué/non raster testés
      (cœur ×26, session ×4) ; invalidation ciblée des tuiles non mesurée séparément.
- [ ] Performance : réparation d'une zone ≤ 256×256 sur un document 12 MP ≤ 2 s sur appareil
      cible (hors décodage/encodage), clone d'un trait ≤ 16 ms de mise à jour par frame de
      gesture et < 2 s pour un trait complet 12 MP ; budget ROI respecté sans dépassement
      mémoire.
      **Non tenu dans la campagne** : `retouche/repair` **3 591 ms** médiane (> 2 000 ms) pour un
      trait de 2 000 px sur 12 MP (campagne du 2026-12-16 pendant la réécriture de
      `retouch.rs`), `clone` 26,8 ms (OK) ; garde ROI 16 MP testée (`reparation_sans_candidat_
      conserve_les_pixels_et_garde_16mp`). **Reste** : optimiser PatchMatch, mesurer zone
      256×256, frame ≤ 16 ms, appareil Android ; confirmer le chiffre sur le commit stable.
- [x] Aucune dépendance ML/ONNX dans le chemin de build ou d'exécution M8 ; aucun golden ni
      asset propriétaire ; libellés génériques sans marque.
      **Vérifié** : aucune dépendance ML ajoutée, mires synthétiques uniquement, libellés
      génériques alignés sur le catalogue.

## Écarts constatés lors de l'audit (2026-12-16, base `bc51d9a`)

- **Réparation** : le cœur implémente désormais un **PatchMatch local déterministe** (patch
  7×7 `REPAIR_PATCH_RADIUS=3`, 5 itérations, propagation + recherche hachée, vote par
  moyenne de patchs, modes `Objet`/`Réparation`/`Correcteur` avec séparation haute/basse
  fréquence et diffusion harmonique, garde ROI `REPAIR_MAX_PIXELS = 16 MP`, aucun candidat =
  pixels d'origine conservés). Tests dédiés : dégradé sans résidu/couture, modes Objet/
  Correcteur, garde 16 MP/transparent/masque plein. `repair_mode` est transmis par
  `session.rs`. **Limite** : performance 3 591 ms sur 12 MP dans la campagne (voir
  `docs/benchmarks/M8-cpu.md`), seuils chiffrés de la fiche (2 %) non mesurés exactement.
- **Clone** : cœur étendu avec `CloneSource::{Delta, Point}`, `with_clone_source`,
  `with_sample_source`, sémantique `aligned` vraie (conservation/ré-ancrage du décalage sur
  la même instance de `RetouchStroke`) et `sample_all` (clone et réparation lisent le
  composite fourni en lecture seule). **Limite d'intégration** : `session.rs` construit
  toujours `RetouchStroke::new(...)` sans source ni tampon composite et crée une nouvelle
  instance par geste ; depuis l'UI/FFI la source reste automatique, `aligned` n'a pas d'effet
  inter-gestes et `sampleAll` retombe sur le calque actif. Aucun contrôle UI de sélection de
  source.
- **Profil radial/pression** : `falloff(distance, hardness)` avec défaut session `hardness`
  0,5 et `pressure_scale` (profil un peu plus dur que le profil doux fixe théorique).
- **Vérifications** : `core/tests/m8_retouch.rs` 26 tests, `pixelity-app/tests/m8_retouch.rs`
  4 tests, Flutter `m8_retouch_test.dart` 9 + `m8_retouch_tools_test.dart` 2. Voir
  `docs/M8.md` §3–§4.2.

## Différences assumées

- La référence s'appuie sur des modèles et des modes propriétaires ; M8 implémente une
  **reconnaissance de patchs classique déterministe** (PatchMatch borné à une ROI) sans
  apprentissage. La qualité est excellente sur textures homogènes/répétitives et plus limitée
  sur les structures sémantiques complexes (visages, architecture fine) : c'est une limite
  assumée documentée, améliorable par M11 sans changer l'API.
- Le correcteur M8 est une approximation classique (haute fréquence PatchMatch + basse
  fréquence harmonique) et non un solveur de Poisson complet ; il suffit au raccord local et
  reste borné en temps.
- Le clone échantillonne au plus proche voisin et fige la source au début du trait (comportement
  propre, plus prévisible pour les tests) ; l'opacité de trait n'est pas un contrôle séparé dans
  le catalogue M8.
- Les paramètres internes (taille de patch, itérations, marge, pyramide) sont définis par nous
  et non exposés dans l'UI M8 ; ils pourront être ajustés sans changer le format.
- RTC-10 (décontamination des couleurs) est V2 et hors du présent lot M8.

## Adaptations Android

- Le pinceau de réparation/clone utilise les gestes tactiles standard (appui simple = stamp,
  glissement = trait) ; la source du clone se choisit par **appui long** (ou bouton « Source »
  dans la barre contextuelle puis tap sur la zone source), sans combinaison clavier obligatoire.
  Un curseur de taille (`size`) et la bascule `aligned`/`sampleAll` sont accessibles dans le
  volet d'options ; cibles ≥ 48 dp.
- Pour un traitement de zone étendue (objet), l'utilisateur peut peindre le masque ou utiliser
  la sélection active ; l'application affiche un indicateur discret si l'opération dépasse
  ~200 ms et l'exécute sur le thread de travail Rust (jamais sur le thread UI). Undo immédiat
  dans l'en-tête ; vibration légère optionnelle en fin de traitement.
- Mode tablette : options du pinceau dans le panneau unique à droite (ADR-0014), aperçu avant/
  après via le mécanisme M5 existant ; TalkBack annonce le mode et l'état de la source de clone.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-15 | M8 | Fiche rédigée, implémentation en cours | `docs/analysis/specs/M8/RTC-01-02-reparation-clone.md`, [ADR-0033](../../../adr/0033-retouche-classique-m8-et-effets.md), `core/pixelity-core/src/retouch.rs` (socle M8). |
| 2026-12-16 | Audit après fusion (`bc51d9a`) | Cœur PatchMatch/clone source/aligned/sampleAll vérifié ; session non câblée pour source/aligned/sampleAll ; réparation > 2 s en campagne | `m8_retouch.rs` 26 verts, `pixelity-app/tests/m8_retouch.rs` 4 verts, Flutter retouche 11 verts ; `docs/benchmarks/M8-cpu.md` (repair 3 591 ms, clone 26,8 ms, smudge 19,1 ms, warp 59,4 ms) ; `docs/M8.md` §3–§4.2. |
