# CRV-01 — Recadrage et redressement non destructifs

- Statut : implémenté
- Domaine : recadrage
- Cible : MVP
- Jalon : M4

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:crop-straighten — https://support.apple.com/guide/pixelmator-pro/pixb0ea7e75d/mac | 2026-12-14 | Guide v5.0 : recadrage avec proportions prédéfinies, redressement angulaire, grille de composition et option d'effacement hors zone (reformulé). |
| SRC-02 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteur `crop` : proportions, redressement −45..45° pas 0,1°, grille Tiers/Diagonale/Aucune, bascule « Supprimer les pixels hors zone » défaut 1. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Recadrer le document et corriger son inclinaison (redressement) sans détruire les pixels
source : l'utilisateur peut revenir en arrière, effacer le recadrage ou appliquer un nouveau
recadrage sur le résultat, et retrouver l'image entière.

## Comportement attendu

- Entrées : `CropSpec { x, y, width, height, angle_degrees }` en pixels source, commandes
  `applyCrop` / `clearCrop`, document courant, éventuel recadrage déjà appliqué.
- Sorties : recadrage stocké dans l'état de session et l'historique ; dimensions effectives du
  document mises à jour à `width × height` ; rendu du document limité à la sortie recadrée ;
  contenu source intact.
- Non destructif : oui — le contenu source n'est jamais rogné ni réécrit ; seule une
  spécification affine est conservée. L'annulation et `clearCrop` restaurent l'image entière.
- Interaction avec : historique (une entrée par application/effacement), dimensions du
  document exposées à l'UI et au renderer, sélection et calques (coordonnées de sortie),
  export (zone recadrée), composition de recadrages successifs.

## Paramètres

### Contrôles du catalogue UI (`crop`)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `ratio` | choix | Libre, Original, 1:1, 4:3, 3:2, 16:9, 9:16 | Libre | — | — | Contrainte de proportions du cadre ; Original reprend le ratio du document source. |
| `straighten` | curseur | −45..45 | 0 | 0,1 | ° | Angle de redressement ; le cœur accepte un angle fini quelconque, l'UI borne à ±45°. |
| `cropOverlay` | choix | Tiers, Diagonale, Aucune | Tiers | — | — | Guide visuel d'aperçu local Flutter uniquement. |
| `deleteOutside` | bascule | 0 / 1 | 1 | — | — | Effacement logique hors cadre ; voir différences assumées. |

### Spécification `CropSpec`

| Champ | Type | Contrainte | Remarque |
|---|---|---|---|
| `x`, `y` | `f32` | finis (non fini ramené à 0) | Coin haut-gauche du rectangle de sortie en coordonnées source. |
| `width`, `height` | entiers | ≥ 1 (0 ramené à 1) | Dimensions de sortie effectives `width × height` pixels, bornées aux dimensions source par `clamped`. |
| `angle_degrees` | `f32` | fini (non fini ramené à 0) | Rotation horaire à l'écran autour du centre du rectangle de sortie. |

## Algorithme de référence

Défini par nous dans `pixelity_core::crop`.

1. **Transformation sortie → source** : le centre de la sortie dans la source est
   `c = (x + width/2, y + height/2)`. Pour un point de sortie `p_out`, le point source est :
   `p_src = T(c) · R(angle_degrees) · T(−width/2, −height/2) · p_out`,
   où `R(θ)` est la rotation horaire écran (même convention que `pixelity_core::geom::Affine`).
   En coordonnées de centre de pixel de sortie `(i + 0,5 ; j + 0,5)`, on obtient le point source
   continu, puis on échantillonne la composition source.
2. **Rendu** : pour un angle nul et `x`, `y` entiers, la copie est **exacte** (chemin direct
   pixel à pixel, sans interpolation). Sinon, échantillonnage bilinéaire 2×2 en linéaire
   prémultiplié `f32` : les texels source ont leur centre en `(k + 0,5 ; l + 0,5)`, les poids
   sont `(1 − fx)(1 − fy)`, `fx(1 − fy)`, `(1 − fx)fy`, `fx·fy` où `fx = p_src.x − 0,5 − ⌊p_src.x − 0,5⌋`
   et de même en y ; hors du document source, le pixel vaut transparent `(0, 0, 0, 0)`, ce qui
   produit des coins transparents si le cadre tourné dépasse la source.
3. **Borne et dimensions effectives** : la fenêtre est bornée par `clamped(source_width,
   source_height)` : dimensions réduites au plus aux dimensions source (au moins 1), centre
   ramené dans le document pour que la fenêtre y tienne entièrement, `x` et `y` recalculés,
   angle conservé. Après `applyCrop`, le document effectif a pour largeur `width` et hauteur
   `height` ; le contenu stocké reste celui de la source complète. Le recadrage est stocké
   dans `HistoryState` avec les calques, réglages, contrôles et contenu (ADR-0017), ce qui rend
   annulation et rétablissement exacts.
4. **Composition de recadrages** : appliquer un second `CropSpec` `(x2, y2, w2, h2, θ2)` sur le
   document déjà recadré par `M1` compose les affines `M = M1 · M2` (sortie 2 → source
   originale). Comme `M1` et `M2` sont des similitudes sans échelle, le résultat reste
   représentable par un `CropSpec` unique :
   - `angle = θ1 + θ2` (laissé fini tel quel) ;
   - `width = w2`, `height = h2` ;
   - centre source `c = M1 · (x2 + w2/2, y2 + h2/2)`, puis
     `x = c.x − w2/2`, `y = c.y − h2/2`.
   Les calculs sont effectués en `f32` ; aucune image intermédiaire n'est rééchantillonnée. Le
   résultat composé est ensuite borné par `clamped`.
5. **Effacement** : `clearCrop` retire la spécification (identité) et restaure les dimensions
   source complètes, y compris après plusieurs recadrages composés ; sans recadrage actif,
   l'opération est sans effet (pas de nouvelle entrée). `deleteOutside` pilote l'effacement
   logique hors cadre dans le document effectif ; le contenu source reste récupérable.
6. **Interface** : Flutter affiche un aperçu local du cadre, de l'angle et de la grille
   (`ratio`, `straighten`, `cropOverlay`) pendant le geste ; la commande `applyCrop` n'est
   envoyée qu'à la validation. Le snapshot expose le recadrage courant et les dimensions
   effectives ; les commandes de sélection convertissent leurs coordonnées affichées vers la
   source et les bornes du résumé de sélection sont exprimées dans la sortie recadrée.

## Cas limites

- `width` ou `height` nul : ramené à 1 par `CropSpec::new` ; `x`, `y` ou `angle_degrees` non
  finis : ramenés à 0 ; aucune panique.
- Cadre dépassant la source : la fenêtre est bornée (`clamped`) pour tenir dans le document
  source ; avec un angle non nul, les coins du rectangle tourné peuvent malgré tout sortir de
  la source et rester transparents.
- `angle_degrees` non nul : coins hors source transparents ; aucun remplissage inventé.
- `angle_degrees = 0` et `x`, `y` non entiers : interpolation bilinéaire sur les bords, sans
  décalage d'un pixel (convention centre de pixel).
- Document 1×1 recadré à 1×1 : copie exacte.
- Angle à la borne UI ±45° : accepté ; au-delà, l'UI borne, le cœur accepte tout angle fini.
- `width × height` très grand par rapport à la source : rendu transparent hors source, aucune
  lecture hors bornes.
- Recadrages successifs : la composition ne doit pas dériver les dimensions effectives ; le
  résultat après annulation d'un recadrage composé revient exactement au recadrage précédent.
- `clearCrop` sans recadrage actif : identité sans erreur et sans nouvelle entrée
  d'historique.
- Recadrage puis peinture : la peinture s'effectue dans les coordonnées de sortie ; l'undo
  restaure d'abord la peinture, puis le recadrage.
- Calque verrouillé : le recadrage est une propriété du document, pas du calque ; il reste
  autorisé sur le document.

## Critères d'acceptation

- [ ] Golden : recadrage aligné avec `x`, `y` entiers et `angle = 0` **pixel-exact** (classe
      géométrie/masques de `docs/PLAN.md` §7.1).
- [ ] Rotation à 90° multiples : **pixel-exacte** (échantillonnage bilinéaire aux centres,
      poids 0/1).
- [ ] Redressement avec angle quelconque : golden interne déterministe **pixel-exact** (notre
      échantillonnage bilinéaire de référence) ; comparaison à l'application de référence :
      classe **Effets** (SSIM ≥ 0,990, ΔE00 moyen ≤ 1,5, max ≤ 4,0) si le noyau de
      rééchantillonnage diffère.
- [ ] Le contenu source reste intact : `clearCrop` et deux annulations/ rétablissements
      restaurent l'image entière octet pour octet.
- [ ] Dimensions effectives après `applyCrop` égales aux dimensions bornées de la fenêtre ;
      après `clearCrop` égales aux dimensions source.
- [ ] Composition de deux recadrages : mêmes pixels que l'application d'une affine composée
      équivalente, aux tolérances d'arrondi `f32` près (documentées dans le test).
- [ ] Aperçu local et résultat validé cohérents (cadre, angle, grille) ; aucun pixel de document
      calculé dans Flutter.
- [ ] Performance : rendu d'un recadrage proportionnel aux pixels de sortie ; pas de budget
      §6 dédié, cache et viewport conformes au budget pan/zoom 60 fps.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- Le recadrage est **non destructif** même avec `deleteOutside = 1` : les pixels hors cadre
  sont logiquement exclus du document effectif mais restent dans le contenu source jusqu'à
  export/rastérisation. Le contrôle conserve sa sémantique de présentation ; la différence
  observable (extension ultérieure du canevas, CRV-04/05) sera traitée par ces outils.
- Rééchantillonnage bilinéaire en linéaire prémultiplié, défini par nous ; pas de Lanczos ni de
  noyau reproduisant la référence en M4 (CRV-06 est un autre jalon).
- Pas de recadrage automatique (AIM-05) ni de redressement automatique en M4.
- Les proportions prédéfinies contraignent le cadre dans l'UI ; le cœur borne la fenêtre aux
  dimensions de la source.
- L'effacement définitif des pixels hors zone n'a pas lieu en M4.

## Adaptations Android

- Un doigt déplace le cadre ou une poignée (cibles ≥ 48 dp) ; deux doigts pan/zoom du canevas
  et ne modifient pas le cadre. La rotation fine se fait par le curseur de redressement ou une
  poignée dédiée, sans geste à deux doigts sur le calque.
- Aperçu local du cadre et de la grille de composition (tiers/diagonale) dans Flutter ;
  validation par bouton, annulation par retour ou bouton.
- Panneau contextuel généré par descripteurs, thème sombre par défaut, retour haptique
  optionnel ; aucun texte de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M4 | Fiche rédigée (spécifié) | Revue croisée avec `ui/lib/domain/catalog.dart`, `docs/FEATURES.md`, `docs/PLAN.md` §5–§7 et `docs/adr/0021-recadrage-vue-et-transformations.md` ; implémentation et goldens M4 attendus. |
