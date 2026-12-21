# RTC-03 / RTC-04 / RTC-06 — Brosses de retouche : éclaircir/assombrir, netteté/adoucir, saturation

- Statut : spécifié — implémentation vérifiée localement, avec écarts de profil (audit 2026-12-16, base bc51d9a)
- Domaine : retouche
- Cible : V1
- Jalon : M8

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:lighten-darken — https://support.apple.com/guide/pixelmator-pro/pix0cc72b2fc/mac | 2026-12-15 | Guide v5.0 : pinceaux d'éclaircissement et d'assombrissement local, avec exposition réglable et plage tonale ciblée (ombres, tons moyens, hautes lumières) (reformulé). |
| SRC-02 | G:sharpen-soften — https://support.apple.com/guide/pixelmator-pro/pix55d4027d6/mac | 2026-12-15 | Guide v5.0 : pinceaux de netteté et d'adoucissement locaux avec force réglable (reformulé). |
| SRC-03 | G:saturation-brush — https://support.apple.com/guide/pixelmator-pro/pix818ea49a1/mac | 2026-12-15 | Guide v5.0 : pinceau de saturation/désaturation local avec force réglable (reformulé). |
| SRC-04 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-15 | Outils `dodge` (« Éclaircir », raccourci O) et `burn` (« Assombrir », raccourci O) : `size` 1..300 px (défaut 60), `exposure` 0..1 (défaut 0,3), `range` choix `Tons moyens`/`Ombres`/`Hautes lumières` (défaut `Tons moyens`). Outils `sharpenBrush` (« Netteté »), `softenBrush` (« Adoucir »), `saturate` (« Saturer », raccourci R) : `size` 1..300 px (défauts 50/50/60), `strength` 0..1 (défaut 0,4). Tous groupe Retouche. |
| SRC-05 | `docs/FEATURES.md` §7 (RTC-03, RTC-04, RTC-06), `docs/PLAN.md` §5 (M8), `docs/ARCHITECTURE.md` §3.1, §3.3 | 2026-12-15 | Retouche locale par pinceaux classiques, déterministes, sans ML ; non destructif par défaut, historique par geste (ADR-0017), moteur de pinceau pur et transactions (ADR-0020). |
| SRC-06 | `core/pixelity-core/src/retouch.rs`, `core/pixelity-core/src/paint.rs`, ADR-0020, ADR-0033 | 2026-12-15 | Socle M8 `pixelity-core::retouch` (en cours) ; modèle de stamp/geste et accumulation par trait existant ; décision ADR-0033 : opérations classiques CPU pures, réversibilité COW. |
| SRC-07 | Formules publiques usuelles des pinceaux de retouche (exposition, masque de plage tonale, masque flou, chroma) | 2026-12-15 | Concepts publics d'exposition en espace linéaire, de flou gaussien séparable et de décomposition luminance/chrominance ; formules retenues définies par nous. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Retoucher localement la lumière, la netteté ou la couleur d'une zone sans passer par un réglage
global ni un calque de réglage, en peignant directement avec un pinceau dont l'effet est
progressif, contrôlable et annulable.

## Comportement attendu

- Entrées : calque raster actif, trait de pinceau en coordonnées document (suite de stamps),
  paramètres du catalogue ; sélection active éventuelle ; alpha du calque. Un calque verrouillé,
  absent ou sans contenu raster est refusé sans mutation.
- Sorties : pixels du calque actif modifiés uniquement dans l'empreinte du trait (∩ sélection) ;
  alpha inchangé pour les trois familles d'opérations ; opérations réalisées en linéaire
  prémultiplié et reconverties en RGBA8 sRGB à l'écriture des tuiles.
- Non destructif : non pour les pixels du calque actif (retouche raster), réversible exactement
  par snapshot COW/undo ; **une seule entrée d'historique par trait** (geste coalescé, icône
  pinceau), aucune entrée intermédiaire par stamp. Travailler sur un calque dupliqué demeure
  possible.
- Interaction avec : sélection (borne l'écriture), masque de calque (inchangé, appliqué à la
  composition), verrouillage (refus), historique (begin/update/end gesture), preview/final
  (mêmes formules et mêmes stamps ; le preview peut être limité au viewport mais applique le même
  opérateur), autres pinceaux (chaque trait est une opération indépendante et ordonnée).

## Paramètres

### Contrôles du catalogue

| Outil | Contrôles | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `dodge` (RTC-03) | `size`, `exposure`, `range` | 1..300 px ; 0..1 ; `Tons moyens`/`Ombres`/`Hautes lumières` | 60 px ; 0,3 ; `Tons moyens` | Éclaircit la plage tonale choisie. |
| `burn` (RTC-03) | `size`, `exposure`, `range` | idem | idem | Assombrit la plage tonale choisie. |
| `sharpenBrush` (RTC-04) | `size`, `strength` | 1..300 px ; 0..1 | 50 px ; 0,4 | Accentue le détail local. |
| `softenBrush` (RTC-04) | `size`, `strength` | 1..300 px ; 0..1 | 50 px ; 0,4 | Adoucit/estompe localement le détail. |
| `saturate` (RTC-06) | `size`, `strength` | 1..300 px ; 0..1 | 60 px ; 0,4 | Augmente la saturation locale. |

### Paramètres internes (définis par nous)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| Espacement des stamps | flottant | 0,02..0,25 | 0,10 | Fraction de `size` ; pas constant sur la polyligne. |
| Dureté implicite | flottant | fixe | 0 | Profil radial doux `w(d) = (1 − smoothstep(0,1,d/R))^0,75` (aucun contrôle `hardness` dans le catalogue retouche) ; `R = size/2`. |
| Gain max d'exposition | flottant | fixe | 2,0 EV | `exposure = 1` applique au maximum ±2 EV au centre du pinceau. |
| Rayon de flou des pinceaux netteté/adoucir | flottant | 0,6..4 px | `clamp(size/12, 0,6, 4)` | `σ` du flou gaussien séparable. |
| Force max de saturation | flottant | fixe | 1,0 | `strength = 1` triple le chroma au centre (facteur `1 + 1·w`). |
| Seuil de couverture nulle | flottant | fixe | 1e-3 | En dessous, pixel non modifié. |

## Algorithme de référence

Commun à toutes les brosses (défini par nous, déterministe) :

1. **Stamps et couverture.** Convertir le geste en stamps régulièrement espacés le long de la
   polyligne (`pas = max(0,5 px, 0,10·size)`), en conservant l'ordre du tracé. Pour chaque pixel
   `p`, la couverture d'un stamp centré en `c` est `w(‖p−c‖/R)` (fonction radiale douce
   ci-dessus, nulle si `d ≥ R`). Pour les brosses **sans mémoire** (dodge, burn, sharpen, soften,
   saturate), maintenir un tampon de couverture par pixel `C(p) = max(C(p), w)` sur tout le
   trait (accumulation par maximum : un aller-retour ou un chevauchement de stamps ne renforce
   pas l'effet au-delà de la couverture du pinceau). L'opération est appliquée de manière
   équivalente à une couverture finale `C(p)` au fil de l'eau ou en fin de trait, avec le même
   résultat ; au moment de l'écriture, `C(p)` est bornée à `[0,1]` et multipliée par la sélection
   active (0/1 ou alpha de sélection).
2. **Espace de travail.** Décoder les pixels du calque actif RGBA8 sRGB en linéaire prémultiplié
   `f32`. Pour un pixel `α > 0`, travailler sur la couleur droite `x = rgb/α`, appliquer
   l'opérateur, borner chaque canal `[0,1]`, re-prémultiplier par `α`. `α = 0` est ignoré.
   L'alpha n'est jamais modifié. `Y = 0,2126·r + 0,7152·g + 0,0722·b` (Rec. 709 linéaire).
3. **Tuiles et historique.** Seules les tuiles 256² intersectant l'empreinte du trait (élargie
   du rayon de flou/de stamp) sont recalculées ; écriture RGBA8 déterministe (mêmes arrondis).
   Une entrée d'historique unique par trait, produite à la fin du geste ; undo/redo exacts.

### RTC-03 — Éclaircir (`dodge`) / Assombrir (`burn`)

4. **Masque de plage tonale** (évalué sur `Y` avant opération) : `m_ombres(Y) = (1−Y)²`,
   `m_moyens(Y) = 4·Y·(1−Y)`, `m_hautes(Y) = Y²` (sommet 1, somme = 1 ; transitions douces).
5. **Exposition** : `E = 2,0 · exposure · C(p) · m_range(Y)` en EV ; facteur
   `g = 2^(+E)` pour `dodge`, `g = 2^(−E)` pour `burn`. Appliquer `x' = clamp(g·x, 0, 1)` à chaque
   canal linéaire. À `exposure = 0` ou hors couverture, `g = 1` (identité exacte) ; la
   multiplication linéaire préserve les rapports chromatiques. `range` sélectionne uniquement
   le masque `m_range` ; les autres plages ne sont pas touchées.

### RTC-04 — Netteté (`sharpenBrush`) / Adoucir (`softenBrush`)

6. **Flou local** : calculer `G_σ(x)` par flou gaussien séparable sur la copie du calque actif
   au début du trait (noyau tronqué à `⌈3σ⌉`, normalisé, bords clamp/extension des tuiles) avec
   `σ = clamp(size/12, 0,6, 4)` px ; calculer par canal linéaire (ou sur luminance et chroma,
   équivalent pour un flou isotrope). Utiliser un instantané figé du calque au début du trait
   pour que l'application de plusieurs stamps ne réinjecte pas le résultat dans le flou.
7. **Application** :
   - `sharpenBrush` : détail `D = x − G_σ(x)` ; sur-échantillon borné par les min/max locaux
     3×3 du canal (réduction des halos, même principe que ADJ-17) puis
     `x' = clamp(x + strength·C(p)·D_borné, 0, 1)`.
   - `softenBrush` : `x' = lerp(x, G_σ(x), strength·C(p))`, borné `[0,1]`.
   À `strength = 0` ou hors couverture : identité exacte. Un flou de rayon `σ` ne lit que les
   pixels dans un halo `⌈3σ⌉` autour du trait.

### RTC-06 — Saturation (`saturate`)

8. **Chrominance** : pour chaque pixel, `s = strength · C(p) · 1,0` ; appliquer
   `x' = clamp(Y + (1 + s)·(x − Y), 0, 1)` (les trois canaux sont recentrés autour de la
   luminance linéaire `Y`, donc la luminance est conservée avant écrêtage et la teinte est
   préservée). `strength = 0` → identité exacte ; `strength = 1` au centre → chroma ×2. Les
   pixels gris (`x = Y`) restent gris (aucune couleur inventée).

## Cas limites

- Calque verrouillé/absent/non raster : refus sans mutation et sans entrée d'historique.
- Trait de longueur nulle (tap) : un stamp unique centré sur le point ; couverture radiale douce.
- `size = 1` : rayon 0,5 px ; au moins le pixel central est couvert selon le profil, pas de
  division par zéro (`R = max(size/2, 0,5)`).
- `exposure = 0`, `strength = 0` : aucune écriture (identité exacte, aucune entrée d'historique
  utile ou entrée neutre sans modification de tuile).
- Pixel noir (`Y = 0`) : `m_ombres = 1`, `dodge` l'éclaircit (gain sur canaux nuls reste nul,
  résultat noir — cohérent avec une multiplication linéaire) ; `burn` reste noir ; saturation
  sans effet. Pixel blanc : `m_hautes = 1`, `burn` l'assombrit, `dodge` reste borné à blanc.
- Pixels très saturés : écrêtage par canal après opération, pas de NaN ni de dépassement.
- Alpha 0 : ignoré ; alpha partiel : couleur droite traitée, alpha inchangé, re-prémultiplication.
- Chevauchement de stamps ou trait qui repasse sur lui-même : la couverture par maximum évite un
  double effet dépendant de la vitesse ; un second trait distinct ré-applique l'effet (nouvelle
  entrée d'historique).
- Bords de tuiles : le flou des pinceaux netteté/adoucir lit un halo de `⌈3σ⌉` pixels ; les
  tuiles voisines sont incluses dans le calcul ou le tampon de travail est étendu, sans couture.
- Très grand trait 12 MP : traitement limité aux tuiles de l'empreinte ; mémoire bornée ;
  l'aperçu peut être mis à jour par lots sans modifier le résultat final.

## Critères d'acceptation

- [x] Identité exacte (goldens pixel-exacts) pour `exposure = 0` et `strength = 0` ; alpha
      strictement inchangé pour tous les pixels traités.
      **Vérifié** : `esquivé_et_brulage_avec_plages_de_luminance`,
      `saturation_et_vibrance_positive`, `nettete_et_adoucissement_3x3`,
      `brosses_formules_lineaires_et_masques_tonaux` (alpha 173 conservé pour les 5 brosses
      photométriques, no-op exact à exposition/force nulle).
- [ ] `dodge` augmente strictement la luminance au centre du pinceau et `burn` la diminue ;
      `range = Ombres` agit préférentiellement sur une mire sombre, `Hautes lumières` sur une
      mire claire, `Tons moyens` sur les gris moyens (mesure de variation de `Y` par zone) ;
      les rapports chromatiques sont conservés à `10⁻³` près avant écrêtage.
      **Partiel** : luminance/plages tonales testées sur mires grises ; conservation chiffrée
      des rapports chromatiques sur pixel coloré non mesurée.
- [ ] `sharpenBrush` augmente le contraste d'une mire haute fréquence (écart-type local) et
      `softenBrush` le réduit, avec un effet nul hors couverture ; le halo est borné par le
      clamp 3×3 (pas de dépassement extrême sur une mire à fort contraste) ; le centre du
      pinceau est affecté plus fortement que le bord (profil monotone).
      **Partiel** : direction du détail et clamp min/max 3×3 testés sur mire à courbure douce
      (`nettete_et_adoucissement_3x3`) ; pas de mesure d'écart-type local ni de test de
      monotonie horizontale du profil.
- [x] `saturate` augmente le chroma d'une mire colorée sans changer sa teinte ni sa luminance
      avant écrêtage ; un gris reste gris ; le facteur au centre correspond à `1 + strength`.
      **Vérifié** : `saturation_et_vibrance_positive` et
      `brosses_formules_lineaires_et_masques_tonaux` (sortie attendue calculée avec
      `Y + (1 + s)(x − Y)`, gris inchangé, force nulle = no-op).
- [ ] Déterminisme : deux exécutions identiques donnent les mêmes tuiles octet pour octet ;
      preview et rendu final cohérents ; aucune dépendance au temps ou à un RNG.
      **Partiel** : déterminisme et indépendance de la cadence testés pour les 9 outils
      (`determinisme_et_base_immuable_pour_tous_les_outils`,
      `cadre_pointeur_et_couverture_maximale_sans_double_effet`) ; aucun aperçu local en UI
      (le geste est streamé directement) mais pas de test dédié « preview vs final » distinct.
- [x] Une seule entrée d'historique par trait ; undo restaure exactement les pixels avant le
      trait (y compris les tuiles non touchées inchangées) ; redo restitue le résultat.
      **Vérifié** côté session/acteur : `core/pixelity-app/tests/m8_retouch.rs`
      (`chaque_outil_modifie_les_pixels_et_cree_une_entree_annulable`,
      `annuler_un_geste_de_retouche_ne_laisse_aucune_trace`), + hors rayon inchangé côté moteur.
- [ ] Performance : trait fluide sur 12 MP (mise à jour par frame ≤ 16 ms pour les tuiles
      visibles/affectées, traitement complet d'un trait ≤ 2 s sur appareil cible) ; aucun
      calcul d'image en Flutter.
      **Reste** : ces 5 brosses ne figurent pas dans `m8_bench` (seuls clone/repair/smudge/warp
      sont mesurés) ; aucune mesure de frame ni Android.
- [x] Refus sur calque verrouillé ; aucun libellé de marque ; tests UI widget des options.
      **Vérifié** : `calque_verrouille_masque_ou_non_raster_est_sans_effet` (9 outils) ;
      `ui/test/m8_retouch_tools_test.dart` (accès rail + tous les contrôles des 9 outils) ;
      libellés génériques.

## Écarts constatés lors de l'audit (2026-12-16, base `bc51d9a`)

- Les formules photométriques (esquive/brûlage ±2 EV + masques tonaux, saturation par
  étirement du chroma, netteté/adoucissement par flou gaussien borné 3×3) sont conformes à la
  fiche et couvertes par des tests à valeurs attendues calculées explicitement ; les tests
  complémentaires `pression_et_plages_tonales_complementaires` couvrent brûlage Ombres et
  pression sur le clone.
- **Profil radial** : `falloff(distance, hardness)` utilise un cœur plein de rayon
  `hardness·R` (défaut session `hardness` 0,5 pour tous les outils) puis un smoothstep, au lieu
  du profil doux fixe `(1 − smoothstep)^0,75` sans contrôle `hardness`. La pression
  (`pressure_sensitivity` défaut 0,6) réduit aussi rayon et couverture.
- `spacing` (défaut 0,10, borné `[0,02, 0,25]`), `smoothing` (0,2) et `pressure` (0,6) sont
  résolus depuis `tool:<id>` et alignés sur les constantes internes vérifiées par
  `m8_catalog_parity.rs`.
- Les contrôles catalogue des 5 brosses sont exposés et persistés dans `ControlStore` ; les
  tests UI vérifient leur présence, pas un parcours Android/TalkBack.
- **Performance** : ces 5 brosses ne figurent toujours pas dans `m8_bench` (seuls clone/
  repair/smudge/warp sont mesurés) ; aucune mesure frame ≤ 16 ms ni Android.
- **Vérifications** : `core/tests/m8_retouch.rs` 26 (dont `pression_et_plages_tonales_
  complementaires`), `pixelity-app/tests/m8_retouch.rs` 4, Flutter retouche 11 tests. Voir
  `docs/M8.md` §3–§4.2.

## Différences assumées

- Les formules précises (profil radial doux, gain max 2 EV, masques tonaux quadratiques,
  rayon de flou dérivé de `size`, conservation de luminance de la saturation) sont **définies
  par nous** : le guide public décrit l'intention et les contrôles, pas les équations.
- Le catalogue ne propose pas de contrôle `hardness` pour ces brosses : le profil est fixé doux
  pour M8 ; un ajout de contrôle resterait additif sans casser le format.
- Le pinceau `saturate` M8 n'augmente que la saturation (le catalogue n'expose pas de direction
  désaturer) ; la désaturation locale reste possible via les réglages globaux/masques.
- Ces brosses modifient les pixels du calque actif (réversibles par undo) et non un calque
  d'effet séparé ; le travail sur calque dupliqué est recommandé, cohérent avec le protocole
  non destructif par défaut de l'application (l'utilisateur peut rastériser/dupliquer).
- Aucune détection sémantique ni ML n'intervient : la plage tonale est un simple masque de
  luminance.

## Adaptations Android

- Taille, exposition/force et plage sont dans le volet d'options du pinceau (panneau unique à
  droite, ADR-0014) ; cibles ≥ 48 dp ; le curseur de taille peut aussi être ajusté par un
  glissement vertical sur le bord du volet.
- Retour visuel immédiat par frame de geste (les tuiles touchées sont recalculées sur le thread
  de travail Rust, coalescence par frame) ; vibration optionnelle au changement de plage ;
  TalkBack annonce outil, plage tonale et valeur ; mode tablette/landscape inchangé.
- Aucun geste propriétaire : appui = stamp, glissement = trait, double-tap sur l'outil = réglages.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-15 | M8 | Fiche rédigée, implémentation en cours | `docs/analysis/specs/M8/RTC-03-04-06-brosses-retouche.md`, [ADR-0033](../../../adr/0033-retouche-classique-m8-et-effets.md), `core/pixelity-core/src/retouch.rs` (socle M8). |
| 2026-12-16 | Audit après fusion (`bc51d9a`) | Formules/identité/alpha/saturation/historique/verrouillage vérifiés ; profil hardness+pression ; perf de ces brosses non mesurée | `m8_retouch.rs` 26 verts, `pixelity-app/tests/m8_retouch.rs` 4 verts, Flutter retouche 11 verts ; voir `docs/M8.md` §3, §4.2, §4.6. |
