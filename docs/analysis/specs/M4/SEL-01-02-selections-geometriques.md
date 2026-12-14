# SEL-01 / SEL-02 — Sélections rectangle, ellipse, lasso et polygone

- Statut : implémenté
- Domaine : sélections
- Cible : MVP
- Jalon : M4

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:geometric-selections — https://support.apple.com/guide/pixelmator-pro/pix92eae1855/mac | 2026-12-14 | Guide v5.0 : sélections rectangulaire et elliptique, modes de combinaison, contour progressif et lissage des bords (reformulé). |
| SRC-02 | G:select-by-drawing — https://support.apple.com/guide/pixelmator-pro/pix5b65e22a7/mac | 2026-12-14 | Guide v5.0 : lasso libre et lasso polygonal par ajout de sommets, fermeture du contour (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteurs `selectRect`, `selectEllipse`, `lasso`, `polygon` : libellés, modes, plages, pas et défauts. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche ; les paramètres
d'interface proviennent du catalogue UI local, pas d'une capture propriétaire.

## Intention

Isoler une zone rectangulaire, elliptique ou de forme libre (lasso ou polygone) pour limiter les
éditions, créer un masque de calque ou remplacer la sélection active par combinaison.

## Comportement attendu

- Entrées : coordonnées pointeur en pixels du document (origine haut-gauche, `f32`), type de forme,
  mode de combinaison, contour progressif, lissage des bords (rectangle), lissage du tracé (lasso),
  sélection active éventuelle.
- Sorties : sélection active mise à jour, représentée par un `TileGrid` de même taille que le
  document source, avec la couverture `v ∈ [0,255]` dans le canal rouge, `g = b = v`, `a = 255`
  si `v > 0` ; une tuile absente vaut une couverture nulle.
- Non destructif : oui — la sélection est un masque de couverture séparé du contenu ; elle ne
  modifie aucun pixel tant qu'elle n'est pas convertie en masque de calque ou utilisée par un
  outil de peinture.
- Interaction avec : modes de combinaison, inversion, contour progressif, dilatation/contraction,
  peinture/gomme (la couverture limite les touches), conversion en masque de calque, historique
  (la sélection fait partie de l'état historisé : chaque commande crée une entrée réversible).

## Paramètres

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `mode` (rectangle) | choix | Nouveau, Ajouter, Soustraire, Intersection | Nouveau | — | — | Les quatre modes sont exposés par le catalogue. |
| `mode` (ellipse, lasso, polygone) | choix | Nouveau, Ajouter, Soustraire | Nouveau | — | — | Le catalogue expose trois modes ; le cœur accepte aussi Intersection. |
| `feather` | curseur | 0..250 | 0 | 1 | px | Contour progressif appliqué à la forme avant combinaison. |
| `antialias` (rectangle) | bascule | 0 / 1 | 1 | — | — | Conservé pour la parité du descripteur ; sans effet sur un rectangle entier aligné. |
| `antialias` (ellipse, lasso, polygone) | moteur | 0 / 1 | 1 | — | — | Anticrénelage activé par défaut ; pas de contrôle dédié dans le catalogue pour ces outils. |
| `smooth` (lasso) | curseur | 0..10 | 3 | 0,1 | niveau | Nombre de passes de Chaikin fermées `ceil(smooth / 2)` (0 à 5). |

Le lasso polygonal n'a pas de paramètre de lissage de tracé.

## Algorithme de référence

Toutes les opérations sont pures et définies par nous. Les coordonnées continues suivent la
convention pixel `(i, j)` = carré `[i, i+1) × [j, j+1)`, centre `(i+0,5 ; j+0,5)`.

1. **Rastérisation de la forme** :
   - rectangle : rectangle **entier** aligné sur la grille de pixels (coordonnées source
     converties en `Rect` entier), rogné au document ; les pixels intérieurs valent 255, les
     autres 0, résultat pixel-exact ; `antialias` est conservé dans la signature sans effet sur
     un rectangle entier ;
   - ellipse : ellipse inscrite dans la boîte englobante du glissement, centre au milieu de la
     boîte, demi-axes `largeur/2` et `hauteur/2` ; avec anticrénelage, 16 sous-échantillons
     réguliers 4×4 par pixel (`m = round(255 × nb_sous_pixels_intérieurs / 16)`) ; sans
     anticrénelage, test du centre du pixel (`255` ou `0`) ;
   - lasso : polyligne des échantillons pointeur fermée entre le dernier et le premier point ;
     si `smooth > 0`, `ceil(smooth / 2)` passes de Chaikin fermées (chaque arête `P→Q` donne
     `0,75·P + 0,25·Q` et `0,25·P + 0,75·Q`, plafonnées à 5 passes) ; moins de trois points
     ou coordonnées non finies → sélection vide ;
   - polygone : segments successifs entre sommets, fermé au double-toucher, au toucher du premier
     sommet ou à validation, trois sommets minimum ;
   - lasso et polygone sont remplis par balayage horizontal en règle **pair-impair** : avec
     anticrénelage, quatre sous-lignes verticales par pixel et recouvrement horizontal exact
     cumulé puis converti en `0..255` ; sans anticrénelage, test du centre du pixel ;
   - le remplissage est limité au cadre du document ; toute partie hors document est ignorée.
2. **Contour progressif de la forme** : si `feather > 0`, flou gaussien séparable sur `m`
     (écart-type `σ = feather / 2`, rayon de noyau `ceil(3σ)` plafonné à la plus grande
     dimension du canevas, bords hors document à 0) ; sinon `m` est inchangé.
3. **Combinaison avec la sélection active** (couverture `v` avant opération, `m` de la forme) :
   - Nouveau : `v' = m` ;
   - Ajouter : `v' = max(v, m)` ;
   - Soustraire : `v' = round(v × (1 − m / 255))` ;
   - Intersection : `v' = min(v, m)`.
   - Sur une sélection vide, Ajouter et Nouveau donnent `m`, Soustraire et Intersection donnent
     une sélection vide.
4. **Écriture et historique** : le résultat est stocké dans la sélection active de session
   (également incluse dans l'état d'historique avec les calques et le recadrage) ; seules les
   tuiles intersectant la boîte englobante utile sont matérialisées ; les pixels de couverture
   nulle ne créent pas de tuile. Chaque commande de sélection crée une entrée d'historique
   étiquetée (« Sélection — Rectangle », etc.) ; annuler/rétablir restaure exactement la
   sélection antérieure.

Le rendu de l'overlay dans l'interface Flutter s'appuie sur le résumé de sélection (boîte
englobante et couverture) et sur un aperçu local de la forme pendant le geste ; il n'affiche pas
un contour pixel par pixel.

## Cas limites

- Glissement de largeur ou hauteur nulle : forme vide ; en mode Nouveau/Intersection la
  sélection devient vide, en mode Ajouter/Soustraire elle est conservée selon les formules.
- Forme entièrement hors document ou sélection vide : résumé sans bornes, couverture nulle ;
  la sélection vide est représentée par l'absence de sélection active dans la session.
- Lasso ou polygone à moins de trois points, coordonnées non finies ou aire nulle : sélection
  vide sans panique.
- Auto-intersection : règle pair-impair déterministe.
- `feather = 250 px` sur un document plus petit que le rayon du noyau : noyau tronqué au cadre,
  bords hors document à 0.
- Document 1×1 : un pixel, couverture valant 0 ou 255 (ou valeur intermédiaire avec
  anticrénelage/flou).
- Mode Ajouter sur sélection déjà pleine : idempotent (`max`).
- Mode Intersection sans sélection active : résultat vide.
- Calque verrouillé ou masqué : sans effet sur la sélection, qui est indépendante des calques.
- Coordonnées hors bornes : rognées au document ; aucune écriture hors grille.

## Critères d'acceptation

- [ ] Golden : géométrie et masques **pixel-exact** au sens de `docs/PLAN.md` §7.1 (SSIM et
      ΔE00 non applicables) pour rectangle, ellipse, lasso et polygone sans flou ni lissage.
- [ ] Déterminisme : même entrée pointeur → même masque octet pour octet, indépendamment de
      l'ordre des tuiles.
- [ ] Les quatre modes vérifient les formules de combinaison sur des mires synthétiques.
- [ ] Contour progressif nul : aucun pixel modifié hors de la boîte englobante de la forme.
- [ ] Aperçu local et résultat après commande cohérents en position et dimensions.
- [ ] Performance : rastérisation d'une forme sur document 12 MP limitée à sa boîte englobante,
      sans allocation de tuiles hors zone ; seuil interne consigné au benchmark M4.
- [ ] Annulation/rétablissement d'une commande de sélection restaure exactement la sélection
      antérieure ; annulation d'une conversion sélection → masque restaure aussi masque et
      contenu (`docs/adr/0017-historique-instantanes-cow.md`).
- [ ] Aucun libellé de marque dans l'interface ; libellés issus du catalogue UI.

## Différences assumées

- L'overlay Flutter trace le **cadre englobant** de la sélection, pas une fourmi volante
  pixel par pixel : adaptation tactile et coût de rendu maîtrisé.
- Le mode Intersection n'est pas encore listé dans le descripteur UI du catalogue pour ellipse,
  lasso et polygone ; le cœur le supporte et le catalogue pourra être complété sans changement
  de contrat.
- Le lissage du lasso est une suite de passes de Chaikin fermées, définie par nous, et non une
  spline reproduisant exactement le comportement de la référence.
- Le lasso polygonal reste un outil tactile : double-toucher, toucher du premier sommet ou
  validation explicite pour fermer, sans contrainte de raccourci clavier.
- Le rectangle est calé sur la grille entière des pixels (pas d'anticrénelage visible) pour un
  résultat pixel-exact ; la bascule `antialias` du descripteur est conservée sans effet sur ce
  cas.
- La sélection active fait partie de l'état historisé : chaque commande de sélection crée une
  entrée, ce qui permet d'annuler une sélection elle-même et pas seulement les éditions qui en
  dépendent.

## Adaptations Android

- Un doigt (ou stylet) dessine la forme ; **deux doigts** annulent le geste en cours et
  basculent en pan/zoom du canevas. Un second doigt pendant un glissement de sélection annule
  la sélection provisoire sans créer d'entrée.
- Poignées et boutons de validation du polygone : cible ≥ 48 dp (`docs/PLAN.md` §4.6), retour
  haptique léger optionnel à la validation.
- Aperçu local de la forme dans Flutter pendant le geste ; la commande typée n'est envoyée
  qu'au relâchement (ou à la validation du polygone).
- Panneau contextuel généré par descripteurs (`ui/lib/domain/catalog.dart`), sans libellé de
  marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M4 | Fiche rédigée (spécifié) | Revue croisée avec `ui/lib/domain/catalog.dart`, `docs/FEATURES.md` et `docs/adr/0019-selections-masques-tuiles.md`. |
| 2026-12-14 | M4 | Implémenté et vérifié | Modules Rust, commandes session/FFI, canevas Flutter et tests (`m4_tools`, `m4_canvas_tools_test`, FFI, goldens `m4_*`) — voir `docs/M4.md` §5. |
