# PNT-01 — Moteur de pinceau

- Statut : implémenté
- Domaine : peinture
- Cible : MVP
- Jalon : M4

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:brushes — https://support.apple.com/guide/pixelmator-pro/pixdcaa7cd75/mac | 2026-12-14 | Guide v5.0 : pinceau avec taille, dureté, opacité, flux, mode de fusion et réponse au stylet (pression, inclinaison) (reformulé). |
| SRC-02 | G:brush-settings — https://support.apple.com/guide/pixelmator-pro/pixde4369e5e/mac | 2026-12-14 | Guide v5.0 : réglages de pinceau et espacement des touches (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteur `brush` (taille 1..500 px défaut 40, dureté 0,7, opacité 1, flux 0,8, pression 0,6, stabilisation 0,2, mode de fusion) et presets `BrushSpec` (espacement 0,02 à 0,3). |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Peindre librement au doigt, à la souris ou au stylet sur le calque actif, avec un rendu de trace
continu, réactif à la pression et à l'inclinaison, et réversible par un seul niveau
d'annulation par geste.

## Comportement attendu

- Entrées : échantillons pointeur `PointerSample { x, y, pressure, tilt_x, tilt_y }`,
  `BrushSettings`, couleur de premier plan de la session, contenu du calque actif, sélection
  active éventuelle.
- Sorties : pixels du calque actif mis à jour en COW dans les tuiles touchées, zones sales
  bornées aux touches, mise à jour de la révision de rendu et de l'historique.
- Non destructif : oui au sens historique — le geste est une transaction réversible unique ;
  la peinture modifie bien les pixels du calque actif (outil raster), pas les calques masqués
  ou verrouillés.
- Interaction avec : sélection active (clippe les touches), mode de fusion du pinceau, opacité
  plafond du trait, gomme (PNT-02), historique (une entrée par geste), viewport Flutter
  (curseur local et frame Rust).

## Paramètres

### Réglages du catalogue UI (`BrushSettings`)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `size` | curseur | 1..500 | 40 | 1 | px | Diamètre nominal des touches. |
| `hardness` | curseur | 0..1 | 0,7 | 0,01 | % | Dureté radiale du profil. |
| `opacity` | curseur | 0..1 | 1 | 0,01 | % | Plafond d'opacité du trait entier. |
| `flow` | curseur | 0..1 | 0,8 | 0,01 | % | Quantité déposée par touche. |
| `pressure` (`pressure_sensitivity`) | curseur | 0..1 | 0,6 | 0,01 | % | Sensibilité à la pression (rayon et intensité). |
| `smoothing` | curseur | 0..1 | 0,2 | 0,01 | % | Stabilisation exponentielle du chemin. |
| `blend` | choix | modes de fusion du catalogue (Traversant ramené à Normal) | Normal | — | — | Mode de fusion appliqué au trait sur le calque. |

### Champs moteur complémentaires (définis par nous)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `spacing` | fraction | 0,01..2 | 0,08 | — | × diamètre | Distance entre touches le long du chemin lissé. |
| `tilt_sensitivity` | curseur | 0..1 | 0,5 | — | % | Sensibilité à l'inclinaison (allongement elliptique). |
| `erase` | booléen | faux / vrai | faux | — | — | Voir `PNT-02-gomme.md` pour la gomme. |
| `color` | RGBA8 | 0..255 par canal | couleur de premier plan | — | — | Couleur de session, non incluse dans `BrushSettings`. |

`PointerSample` : `x`, `y` en pixels document `f32` (origine haut-gauche) ; `pressure ∈ [0, 1]`
(valant 1 si la valeur est absente, nulle ou non finie, puis bornée à `[0,05 ; 1]`) ;
`tilt_x`, `tilt_y ∈ [−1, 1]` normalisés (0 en l'absence d'inclinaison). Le mode `Traversant`
est réservé aux groupes ; le constructeur de réglages du pinceau le ramène à `Normal`.

## Algorithme de référence

Module pur `pixelity_core::paint`, sans horloge, sans système, sans GPU. Les calculs de couleur
et d'alpha s'effectuent en `f32` linéaire prémultiplié ; le stockage reste en tuiles RGBA8 sRGB
(cf. ADR-0007 et ADR-0020). Chaque geste crée un `PaintStroke` :

1. **Stabilisation** : pour chaque nouvel échantillon brut, le point lissé suit
   `p ← p + α (q − p)` avec `α = 1` si `smoothing = 0`, sinon
   `α = clamp(1 − 0,95 × smoothing, 0,05, 1)`. Le premier échantillon initialise `p = q` et
   tamponne immédiatement une touche. La pression et l'inclinaison du dernier échantillon
   brut sont utilisées pour les touches émises le long du segment lissé.
2. **Interpolation des touches** : le long du trajet lissé, on place une touche tous les
   `d = max(0,5 px, spacing × size)` en conservant le reliquat de distance d'un segment au
   suivant ; une touche est placée au premier point. Un simple clic produit une touche unique.
   À la fin du geste (`finish`), si la position lissée diffère de la dernière touche de plus de
   `0,01 px`, une dernière touche est tamponnée à cette position.
3. **Profondeur de touche** :
   - rayon de base `R0 = size / 2` ;
   - pression normalisée `p ∈ [0,05 ; 1]` (valeur absente/nulle/non finie = 1) ;
     `k_p = 1 − pressure_sensitivity × (1 − p)` module le rayon `R = R0 × k_p` et
     l'intensité `I = k_p` ;
   - inclinaison : magnitude `t = min(1, sqrt(tilt_x² + tilt_y²))`, direction unitaire
     `θ = atan2(tilt_y, tilt_x)`. Si `tilt_sensitivity > 0` et `t > 0`, l'empreinte est une
     ellipse orientée selon `θ`, de demi-grand axe `a = R × e` dans la direction de
     l'inclinaison et de demi-petit axe `b = R` perpendiculairement, avec
     `e = 1 + 1,5 × tilt_sensitivity × t` ; sinon l'empreinte est un disque de rayon `R` ;
   - profil radial : pour un pixel de centre `(x, y)` et d'offset `(dx, dy)`, on calcule
     `(u, v)` par projection sur les axes de l'ellipse puis `q = sqrt((u/a)² + (v/b)²)`.
     Le profil vaut `1` si `q ≤ hardness`, `1 − smoothstep((q − hardness) / (1 − hardness))`
     si `hardness < q < 1`, `0` sinon, avec `smoothstep(t) = 3t² − 2t³` ;
   - incrément de touche : `inc = flow × I × profil(q) × couverture_sélection / 255`, borné à
     `[0, 1]`. Sans sélection active, la couverture vaut 1 partout.
4. **Accumulation par trait** : `PaintStroke` conserve une **base immuable** (instantané du
   calque actif au début du geste) et une **grille accumulée creuse** (une tuile `f32` par
   tuile 256² touchée) initialisée transparente. Chaque touche est accumulée en source-over :
   `a_new = a + inc × (1 − a)`. L'opacité du trait plafonne l'accumulation :
   `alpha_final = accum × opacity`. Pour chaque pixel touché, le pixel de sortie est recalculé
   depuis la base avec `alpha_final` et la couleur du pinceau selon le mode de fusion choisi
   (linéaire prémultiplié), puis stocké en RGBA8 sRGB dans la grille cible. La grille accumulée
   ne dépend que de la séquence d'échantillons, pas du découpage en mises à jour.
5. **Zones sales et tuiles** : la boîte de chaque touche (cercle ou ellipse englobante) est
   ajoutée à la zone sale du trait, bornée au document ; seules les tuiles intersectées sont
   recalculées à chaque mise à jour, et une tuile n'est matérialisée dans la cible qu'une fois
   par touche utile.
6. **Transaction d'historique** : le geste appelle `begin_gesture` au premier lot de pixels
   sales, `update_gesture` à chaque lot suivant (remplace l'entrée courante) et `end_gesture`
   au relâchement. Une seule entrée d'historique par geste ; l'annulation restaure la base
   exacte. Un geste qui ne modifie aucun pixel (opacité nulle, flux nul, sélection vide, calque
   vide, couleur alpha nulle) ne crée pas d'entrée.
7. **Contraintes** : calque actif non raster, verrouillé ou absent → aucune mutation (le
   démarrage de trait est ignoré sans erreur). La sélection active est lue en couverture
   `r / 255` par pixel (échantillonnage au pixel, sans interpolation) et multiplie l'incrément
   de chaque touche.

## Cas limites

- Pression absente, nulle ou non finie : normalisée à 1 (comportement souris) ; une pression
  très faible est bornée à 0,05, ce qui laisse un rayon et une intensité minimaux non nuls.
- Pinceau taille 1 px : une touche = un pixel au centre, profil évalué au centre du pixel.
- `hardness = 1` : profil binaire (1 à l'intérieur, 0 à l'extérieur) ; `hardness = 0` :
  dégradé doux jusqu'au bord.
- `spacing` proche de 0,01 : très nombreuses touches ; le coût reste borné par les tuiles
  sales, pas par le nombre de touches sur les tuiles inchangées. `spacing` est borné à
  `[0,01 ; 2]` par le moteur.
- `opacity = 0` ou `flow = 0` : aucun pixel modifié, pas d'entrée d'historique.
- Inclinaison nulle ou `tilt = 0` : empreinte circulaire, aucune division par zéro.
- Chemin revenant sur lui-même : l'accumulation source-over sature à 1, l'opacité plafond
  est respectée ; pas d'assombrissement au-delà du plafond.
- Sélection partielle (couverture `v` intermédiaire) : les touches sont atténuées
  proportionnellement, sans débordement hors sélection.
- Document 1×1 : une touche au centre modifie le pixel selon le profil.
- Geste interrompu par un second doigt (pan/zoom) : le geste outil est annulé sans entrée
  d'historique, ou validé selon la règle UI-03 (annulation retenue en M4).
- Très grand pinceau (500 px) sur bord du document : empreinte tronquée aux bornes, aucune
  allocation hors document.

## Critères d'acceptation

- [ ] Golden interne : sortie du moteur **pixel-exacte** (notre propre sortie de référence,
      mires synthétiques : pression, inclinaison, dureté, flux, opacité, stabilisation,
      sélection).
- [ ] Comparaison perceptuelle à l'application de référence : classe **Retouche** de
      `docs/PLAN.md` §7.1 — SSIM ≥ 0,970, ΔE00 moyen ≤ 2,5, max ≤ 6,0 (différences de profil
      assumées).
- [ ] Un seul niveau d'annulation par geste ; annulation et rétablissement restaurent les
      pixels exactement, sans copie de tuiles non touchées.
- [ ] Le résultat final est indépendant du découpage des appels `update_gesture` (mêmes
      échantillons → mêmes pixels).
- [ ] Zones sales bornées aux touches : aucune tuile hors boîte englobante du trait n'est
      invalidée.
- [ ] Performance : trait de pinceau 2048² à 60 fps et input-to-photon ≤ 50 ms
      (`docs/PLAN.md` §6, DoD M4) ; échantillons d'entrée à 120 Hz consommés sans accumulation
      de retard.
- [ ] Preview et rendu final identiques ; Flutter n'effectue aucun calcul de pixels de calque.
- [ ] Aucun libellé de marque dans l'interface ; libellés issus du catalogue UI.

## Différences assumées

- `spacing = 0,08` (plage 0,01..2) et `tilt_sensitivity = 0,5` sont des défauts moteur définis
  par nous, absents du descripteur `brush` du catalogue (l'espacement n'y figure que dans les
  presets `BrushSpec`) ; les plages sont documentées ci-dessus pour le futur panneau de
  réglages avancés.
- La bibliothèque de pinceaux est propre (presets du catalogue local), sans reprise de
  ressources ou de formes propriétaires.
- Le rendu est un profil radial `smoothstep` et une ellipse orientée par l'inclinaison, définis
  par nous ; il ne reproduit pas un moteur de brosse texturé ou dynamique de marque.
- Le mode `Traversant` est réservé aux groupes ; le constructeur de réglages du pinceau le
  ramène à `Normal`.
- Le plafond d'opacité est appliqué après accumulation du trait (un seul mélange par trait au
  lieu d'un mélange par touche) : le comportement de superposition à l'intérieur d'un trait
  est volontairement maîtrisé et reproductible.
- Pas de rejet de paume matériel spécifique dans le cœur : le filtrage est délégué à Android
  et à la règle de gestes UI-03.

## Adaptations Android

- Un doigt ou un stylet peint ; **deux doigts** pan/zoom. Un second doigt pendant un trait
  annule le trait en cours (aucune entrée d'historique) et bascule en navigation.
- Stylet S-Pen / USI : pression et inclinaison transmises via `PointerSample` ; souris et
  doigt utilisent pression 1 et inclinaison 0 par défaut (pression issue de `MotionEvent` si
  disponible).
- Curseur pinceau : contour circulaire (ou elliptique selon l'inclinaison) dessiné localement
  par Flutter à la taille réelle du diamètre, sans aller-retour Rust par frame.
- Panneau contextuel généré par descripteurs, cibles ≥ 48 dp, retour haptique optionnel ;
  aucune dépendance à un clavier.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M4 | Fiche rédigée (spécifié) | Revue croisée avec `ui/lib/domain/catalog.dart`, `docs/FEATURES.md`, `docs/PLAN.md` §5–§7 et `docs/adr/0020-moteur-pinceau-transactions.md` ; implémentation et goldens/benchmarks M4 attendus. |
