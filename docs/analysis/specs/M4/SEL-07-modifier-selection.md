# SEL-07 — Modifier une sélection : inverser, contour progressif, dilater, contracter

- Statut : implémenté
- Domaine : sélections
- Cible : V1
- Jalon : M4

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:modify-selections — https://support.apple.com/guide/pixelmator-pro/pix6e781ba66/mac | 2026-12-14 | Guide v5.0 : commandes de modification de sélection (inversion, contour progressif, dilatation/contraction, lissage) et sélection vers masque (reformulé). |
| SRC-02 | G:selection-to-mask — https://support.apple.com/guide/pixelmator-pro/d75p183x6p5k/mac | 2026-12-14 | Guide v5.0 : conversion d'une sélection en masque de calque (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Contrôle `feather` partagé par les outils de sélection : plage 0..250 px, défaut 0, pas 1. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Ajuster une sélection existante sans redessiner : l'inverser, adoucir son bord, l'étendre ou la
réduire, puis éventuellement la convertir en masque de calque.

## Comportement attendu

- Entrées : sélection active (`TileGrid` de couverture, cf. `SEL-01`/`SEL-02`), commande
  d'inversion, rayon de contour progressif, rayon de dilatation ou de contraction.
- Sorties : nouvelle sélection active de même taille de document, toujours au format
  `r = g = b = v`, `a = 255` si `v > 0`, tuile absente = 0 ; résumé bornes + couverture recalculé.
- Non destructif : oui — opérations pures sur le masque de couverture ; aucun pixel de calque
  n'est touché.
- Interaction avec : peinture/gomme (la nouvelle couverture clippe les touches), conversion en
  masque de calque (édition de calque), historique (la sélection active et le recadrage sont
  inclus dans l'état historisé : chaque commande de modification crée une entrée réversible,
  de même que l'effacement de sélection).

## Paramètres

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| Contour progressif (`feather`) | curseur | 0..250 | 0 | 1 | px | Même contrôle que les outils de sélection ; `0` = sans effet. |
| Dilater / contracter | entier | 1..100 (cible UI définie par nous) | 1 | 1 | px | Deux commandes distinctes : dilater (`GrowSelection`) et contracter (`ShrinkSelection`) ; rayon ≤ 0 = identité côté cœur. |
| Inverser | action | — | — | — | — | Remplace `v` par `255 − v` sur tout le document. |

Le lissage global d'une sélection n'est pas un paramètre distinct en M4 : le contour progressif
et le lissage de tracé du lasso couvrent l'adoucissement des bords ; toute opération de lissage
spécifique supplémentaire relèverait d'une évolution ultérieure du catalogue.

## Algorithme de référence

Défini par nous, dans le module pur de sélection, en `f32` borné à `[0, 255]` pour les calculs
intermédiaires puis quantifié au plus proche.

1. **Inversion** : pour chaque pixel, `v' = 255 − v`. Une sélection vide devient la couverture
   pleine du document (255 partout) ; une sélection pleine devient vide (toutes les tuiles
   peuvent être libérées).
2. **Contour progressif** : si `feather <= 0` ou non fini, copie identique. Sinon, flou
   gaussien séparable : `σ = feather / 2`, rayon de noyau
   `R = min(max(width, height), max(1, ceil(3σ)))`, poids `w(i) = exp(−i² / (2σ²))` normalisés
   sur `[−R, R]`. Passage horizontal puis vertical sur la couverture, avec **zéro hors
   document** (le bord du document n'est pas répliqué).
3. **Dilatation et contraction** : morphologie sur disque euclidien de rayon entier `r > 0`
   (`dx² + dy² ≤ r²`). Pour chaque pixel `(x, y)` :
   - dilatation : `v'(x, y) = max_{dx²+dy² ≤ r²} v(x + dx, y + dy)`, voisins hors document
     traités comme `0` (aucune matière créée hors document) ;
   - contraction : `v'(x, y) = min_{dx²+dy² ≤ r²} v(x + dx, y + dy)`, voisins hors document
     traités comme `255` (une sélection pleine reste pleine aux bords du document) ;
   - `r <= 0` : copie identique.
4. **Résumé** : bornes = plus petit rectangle `[x0, x1) × [y0, y1)` contenant tous les pixels de
   couverture non nulle, ou « vide » si aucun ; couverture
   `covered = (Σ v / 255) / (largeur × hauteur) ∈ [0, 1]` (fraction du canevas couverte). Quand
   un recadrage est actif, les bornes sont exprimées et rognées dans les coordonnées de sortie.
   Ce résumé est exposé dans l'instantané de session ; Flutter trace le cadre englobant
   correspondant.
5. **Sélection vers masque de calque** : le masque du calque actif est remplacé (ou créé) par
   une copie de la grille de sélection (`r = g = b = v`, pixels hors sélection à 0/transparent,
   `a = 255` sur les pixels non nuls) ; le calque reçoit `has_mask = true`. La composition du
   rendu lit le canal rouge du masque (`docs/adr/0018-modele-rendu-derive.md`). L'opération est
   une édition de calque : elle crée une entrée d'historique et son annulation restaure le
   masque précédent (ou l'absence de masque).

## Cas limites

- Sélection vide : inversion → couverture pleine ; contour progressif, dilatation et contraction
  → sélection vide ; conversion en masque → absence de sélection donc opération sans effet.
- Sélection pleine : inversion → vide ; dilatation → pleine ; contraction → pleine (voisins
  hors document neutres à 255).
- Très petit rayon de sélection : la contraction jusqu'à disparition produit une sélection vide
  sans erreur.
- `feather = 250 px` sur document plus petit que le noyau : noyau tronqué au cadre, zéro hors
  document.
- Document 1×1 : inversion bascule 0 ↔ 255 ; dilatation idempotente ; contraction laisse 255
  inchangé.
- Contraction avec rayon supérieur aux dimensions du document : selon le contenu, sélection
  vide ou pleine (minimum global si le rayon couvre le canevas), sans panique ni index hors
  bornes.
- Calque actif absent ou sans masque : la conversion sélection → masque ne s'applique qu'à un
  calque existant ; le calque reçoit `has_mask = true` et le masque est persisté dans
  `ContentMap`.
- Aucune sélection active : inversion → couverture pleine ; contour progressif, dilatation,
  contraction et conversion en masque → sans effet (pas de nouvelle entrée si rien ne change
  autrement que par l'inversion).

## Critères d'acceptation

- [ ] Golden : inversion, contour progressif, dilatation et contraction **pixel-exact** au sens
      de `docs/PLAN.md` §7.1 (classe géométrie/masques/vecteurs).
- [ ] `feather = 0` et rayon `0` sont des identités strictes (aucune tuile clonée inutilement).
- [ ] Inversion deux fois de suite redonne exactement la couverture initiale.
- [ ] Dilatation puis contraction ne crée pas de pixel hors document ; contraction puis
      dilatation reste bornée par le document ; une sélection pleine reste pleine après
      contraction aux bords.
- [ ] Le résumé bornes/couverture est cohérent avec le masque après chaque opération.
- [ ] Annulation/rétablissement de chaque commande de modification restaure exactement la
      sélection active (la sélection est dans l'état historisé).
- [ ] Conversion sélection → masque : annulation restaure exactement masque et contenu
      antérieurs ; rétablissement réapplique le même masque.
- [ ] Preview et rendu final utilisent le même calcul ; aucun pixel calculé dans Flutter.
- [ ] Performance : opérations sur document 12 MP sans allocation de tuiles hors zone ;
      seuil interne consigné au benchmark M4.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- La morphologie utilise un disque euclidien exact (max/min sur voisinage) plutôt qu'un noyau
  approché séparable ; le résultat est déterministe et défini par nous. Les bords hors document
  sont neutres (0 en dilatation, 255 en contraction) pour préserver une sélection pleine.
- Le contour progressif est un gaussien séparable avec `σ = rayon / 2` et bord hors document à
  zéro ; la référence peut différer sur la forme exacte de la transition.
- Le lissage global de sélection n'est pas exposé comme commande distincte en M4 (voir
  paramètres) ; le contour progressif et le lissage de tracé du lasso couvrent le besoin
  d'adoucissement.
- La sélection est stockée en couverture 8 bits pour partager le format des masques et des
  tuiles ; pas de sélection vectorielle persistante en M4.

## Adaptations Android

- Les commandes de modification sont accessibles depuis le panneau contextuel de sélection
  (cibles ≥ 48 dp) ; l'inversion est une action directe, le contour progressif et
  dilater/contracter sont des curseurs.
- Un doigt agit sur le canevas, deux doigts pan/zoom ; les modifications de sélection ne
  nécessitent aucun geste combiné.
- Retour haptique léger optionnel après application d'une modification ; overlay mis à jour par
  le cadre englobant sans animation coûteuse.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M4 | Fiche rédigée (spécifié) | Revue croisée avec `ui/lib/domain/catalog.dart`, `docs/FEATURES.md`, `docs/adr/0019-selections-masques-tuiles.md` et `docs/adr/0018-modele-rendu-derive.md` ; implémentation et goldens M4 attendus. |
