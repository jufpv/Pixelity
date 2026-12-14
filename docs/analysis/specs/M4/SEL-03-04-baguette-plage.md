# SEL-03 / SEL-04 — Baguette magique et sélection par plage de couleurs

- Statut : implémenté
- Domaine : sélections
- Cible : V1
- Jalon : M4

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:selections-intro — https://support.apple.com/guide/pixelmator-pro/pix320ebf970/mac | 2026-12-14 | Guide v5.0 : sélection par similarité de couleur avec tolérance, option de contiguïté et échantillonnage des calques (reformulé). |
| SRC-02 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteurs `wand` et `colorSelect` : libellés, plages, pas et défauts. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Sélectionner rapidement une zone de couleur homogène (baguette magique à partir d'un point
cliqué) ou toutes les zones d'une image proches d'une couleur échantillonnée (plage de
couleurs), avec une tolérance réglable et, pour la baguette, la possibilité de se limiter à la
zone contiguë.

## Comportement attendu

- Entrées : point cliqué en coordonnées document, image source (calque actif ou composition
  visible), tolérance/plage, adoucissement, contiguïté, échantillonnage tous calques, contour
  progressif, sélection active éventuelle.
- Sorties : sélection active mise à jour au format `TileGrid` de la même taille que le document
  (couverture dans le canal rouge, `g = b = v`, `a = 255` si `v > 0`, tuile absente = 0).
- Non destructif : oui — aucun pixel de calque n'est modifié ; la sélection limite les éditions
  ultérieures et peut devenir un masque de calque.
- Interaction avec : modes de combinaison (Nouveau par défaut ; le cœur accepte Ajouter,
  Soustraire, Intersection), inversion, contour progressif, peinture/gomme, conversion en
  masque, historique (chaque commande de sélection est une entrée réversible).

## Paramètres

### Baguette magique (`wand`)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `tolerance` | curseur | 0..100 | 15 | 1 | % | Seuil de distance colorimétrique normalisée. |
| `contiguous` | bascule | 0 / 1 | 1 | — | — | `1` : remplissage 4-connexe depuis le point cliqué ; `0` : scan de tout le document. |
| `sampleAll` | bascule | 0 / 1 | 0 | — | — | `0` : calque actif ; `1` : composition des calques visibles. |
| `feather` | curseur | 0..250 | 0 | 1 | px | Contour progressif appliqué après seuillage. |

### Sélection par couleur (`colorSelect`)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `range` | curseur | 0..100 | 30 | 1 | % | Demi-largeur de la plage autour de la couleur de référence. |
| `smoothness` | curseur | 0..100 | 20 | 1 | % | Largeur de la bande de transition douce au-delà de `range`. |

Le catalogue n'expose pas de contrôle de mode pour ces deux outils ; la commande typée accepte
les quatre modes de combinaison avec `Nouveau` par défaut. Elle accepte aussi `sample_all`
(calques visibles) pour la plage de couleurs, avec `false` par défaut en l'absence de contrôle
UI.

## Algorithme de référence

Défini par nous, déterministe, sans dépendance à l'interface.

1. **Couleur de référence** : pixel sous le pointeur dans l'image source. Pour la baguette
   comme pour la plage de couleurs, l'image source est le contenu raster du calque actif si
   `sampleAll = 0`, ou la composition des calques visibles si `sampleAll = 1`. Si aucun calque
   raster actif n'est disponible et `sampleAll = 0`, la sélection produite est vide ; si le
   point est hors document, la baguette contiguë renvoie une sélection vide et la variante non
   contiguë utilise la couleur transparente comme germe.
2. **Distance colorimétrique** : les deux couleurs sont comparées directement en RGBA8 sRGB
   (canaux non prémultipliés) :
   `d = 100 × sqrt(Δr² + Δg² + Δb² + Δa²) / 510` (exprimée en pourcentage `∈ [0, 100]`).
   Une couleur identique vaut `0` ; noir opaque et blanc opaque sont distants d'environ
   `86,6 %`.
3. **Baguette magique** : un pixel est retenu si `d ≤ tolerance` (tolérance en pourcentage
   bornée `[0, 100]`). Si `contiguous = 1`, parcours en largeur 4-connexe à partir du pixel
   cliqué en s'arrêtant aux pixels non retenus ; si `contiguous = 0`, balayage de tous les
   pixels du document. La couverture initiale est binaire (`255` retenu, `0` sinon) ; si
   `feather > 0`, flou gaussien séparable d'écart-type `σ = feather / 2`, noyau `ceil(3σ)`,
   bords hors document à 0.
4. **Sélection par couleur** : pour chaque pixel, de distance `d` au pixel cliqué, la
   couverture est :
   - `255` si `d ≤ range` ;
   - `0` si `smoothness = 0` ;
   - `round(255 × clamp(1 − (d − range) / smoothness, 0, 1))` sinon.
   Le balayage couvre tout le document, sans contiguïté.
5. **Combinaison et historique** : la couverture obtenue est combinée à la sélection active
   avec les formules de `SEL-01`/`SEL-02` (Nouveau `m`, Ajouter `max`, Soustraire
   `round(v × (1 − m/255))`, Intersection `min`). Les tuiles touchées sont clonées en COW ;
   les tuiles vides ne sont pas créées. La commande crée une entrée d'historique (« Sélection —
   Baguette magique », « Sélection — Plage de couleurs ») ; l'annulation restaure la sélection
   antérieure.

## Cas limites

- `tolerance = 0` : seuls les pixels de distance exactement nulle sont retenus.
- `tolerance = 100` : tous les pixels du domaine (contigu ou non) sont retenus, la distance
  maximale étant 100 %.
- `range = 0, smoothness = 0` : sélection des pixels strictement de même couleur RGBA8.
- `range = 100` : tous les pixels sont retenus (couvercle 255).
- `range + smoothness > 100` : la bande de transition s'étend au-delà de 100 % mais la
  couverture est bornée à `[0, 255]` par le `clamp`.
- Point cliqué hors document : sélection vide en mode contigu ; en mode non contigu, germe
  transparent. Calque actif sans contenu raster avec `sampleAll = 0` : sélection vide.
- Image 1×1 : pixel retenu ou non selon `d`.
- Calques masqués ou invisibles : exclus de la composition quand `sampleAll = 1`.
- Très grande image : la baguette non contiguë et la sélection par couleur parcourent tout le
  document ; le coût est linéaire en nombre de pixels, le résultat n'allouant que les tuiles
  utiles.
- `feather` très grand sur petit document : noyau tronqué au cadre, bords hors document à 0.

## Critères d'acceptation

- [ ] Golden : masques **pixel-exact** au sens de `docs/PLAN.md` §7.1 (classe géométrie/masques)
      pour la baguette (contiguë et non contiguë, tous seuils) et la sélection par couleur.
- [ ] `tolerance = 0` et `tolerance = 100` respectent les bornes ci-dessus.
- [ ] La contiguïté est strictement 4-connexe : un pixel diagonal non retenu ne fuit pas.
- [ ] `sampleAll = 1` n'inclut aucun calque invisible ; `sampleAll = 0` ignore les autres calques.
- [ ] La commande de sélection crée une entrée d'historique et l'annulation restaure la
      sélection précédente.
- [ ] Preview et rendu final produisent la même sélection ; pas de calcul de pixels par Flutter.
- [ ] Performance : scan complet 12 MP sans allocation de tuiles hors zone ; seuil interne
      consigné au benchmark M4.
- [ ] Annulation/rétablissement d'une commande de sélection restaure exactement la sélection
      antérieure ; conversion sélection → masque réversible via l'historique (ADR-0017).
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- La distance colorimétrique est une distance euclidienne normalisée sur RGBA8 sRGB direct,
  définie par nous ; elle ne prétend pas reproduire une formule interne non publiée.
- La sélection par couleur s'appuie sur un clic d'échantillonnage et un balayage global, sans
  mode de combinaison exposé dans le catalogue actuel ; le cœur accepte les quatre modes et un
  paramètre `sample_all` sans contrôle UI dédié.
- Le contour progressif de la baguette est un flou gaussien séparable appliqué au masque
  binaire, alors que la référence peut utiliser un adoucissement de bord différent.
- Pas de prévisualisation plein document à chaque déplacement de curseur : le recalcul n'est
  déclenché qu'à la validation (ou avec anti-rebond côté UI), pour tenir le budget tactile.

## Adaptations Android

- Un toucher/glissement sur le canevas échantillonne la couleur et applique l'outil ; deux
  doigts annulent le geste et passent en pan/zoom.
- Les réglages (tolérance, contiguïté, échantillonnage, contour progressif ; plage,
  adoucissement) restent dans le panneau contextuel généré par descripteurs, cibles ≥ 48 dp.
- Retour haptique léger optionnel à la validation ; pas de dépendance à un clavier ou à un
  clic droit.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M4 | Fiche rédigée (spécifié) | Revue croisée avec `ui/lib/domain/catalog.dart`, `docs/FEATURES.md` et `docs/adr/0019-selections-masques-tuiles.md`. |
| 2026-12-14 | M4 | Implémenté et vérifié | Modules Rust, commandes session/FFI, canevas Flutter et tests (`m4_tools`, `m4_canvas_tools_test`, FFI, goldens `m4_*`) — voir `docs/M4.md` §5. |
