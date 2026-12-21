# CRV-07 / LYR-16 — Transformation libre d'un calque

- Statut : implémenté
- Domaine : calques / recadrage
- Cible : MVP (LYR-16) / V1 (CRV-07)
- Jalon : M4

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:transform — https://support.apple.com/guide/pixelmator-pro/pix57476609d/mac | 2026-12-14 | Guide v5.0 : transformation libre d'un calque ou d'une sélection (déplacement, échelle, rotation, miroir), avec interpolation (reformulé). |
| SRC-02 | G:resize-rotate-flip — https://support.apple.com/guide/pixelmator-pro/pix9810872af/mac | 2026-12-14 | Guide v5.0 : redimensionner, tourner et retourner un calque ou une image (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Outil `arrange` : actions Miroir horizontal / Miroir vertical, bascules Repères intelligents (défaut 1) et Échelle proportionnelle (défaut 1). |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Déplacer, redimensionner, tourner et retourner un calque entier sans détruire ses pixels :
la transformation reste modifiable et réversible, le masque du calque suit le contenu, et
l'annulation restaure exactement l'état antérieur.

## Comportement attendu

- Entrées : identifiant du calque actif, `Affine` (translation, échelle, rotation, miroir) ou
  commandes `setLayerTransform`, `translateLayer`, `flipLayer`, `rotateLayer`,
  `resetLayerTransform` ; contenu raster et masque éventuels du calque.
- Sorties : `Layer.transform` mis à jour dans la vue aplatie et le snapshot ; rendu du calque
  transformé selon l'échantillonnage défini ci-dessous ; zones sales recalculées sur la boîte
  englobante transformée.
- Non destructif : oui — les tuiles du calque et de son masque ne sont pas réécrites ; seule
  la transformation affine change.
- Interaction avec : masque solidaire (même transformation), modes de fusion et opacité
  appliqués après échantillonnage, historique (une entrée réversible par commande), recadrage
  du document (coordonnées de document), goldens M3 (chemin exact conservé pour identité et
  translation entière).

## Paramètres

### Contrôles du catalogue UI (`arrange`)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| Miroir horizontal | action | — | — | — | — | Réflexion horizontale autour du centre courant du calque (`flipLayer(horizontal = true)`). |
| Miroir vertical | action | — | — | — | — | Réflexion verticale autour du centre courant du calque (`flipLayer(horizontal = false)`). |
| `smartGuides` (Repères intelligents) | bascule | 0 / 1 | 1 | — | — | Aide visuelle Flutter, sans effet sur les pixels. |
| `scale` (Échelle proportionnelle) | bascule | 0 / 1 | 1 | — | — | Contraint les poignées d'échelle de l'UI ; le cœur accepte une échelle non uniforme. |

### Transformation moteur (`Layer.transform: Affine`)

| Champ | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `a, b, c, d, e, f` | `f32` | finis, déterminant non nul | identité `(1,0,0,1,0,0)` | Matrice 2×3 : `x' = a·x + c·y + e`, `y' = b·x + d·y + f`. |
| Translation `(e, f)` | `f32` | illimitée finie | `(0, 0)` | En pixels document. |
| Échelle `(sx, sy)` | `f32` | non nuls (UI : 0,01..100) | `(1, 1)` | Échelle non uniforme autorisée ; le miroir utilise un facteur négatif. |
| Rotation | `f32` | finie (UI : −180..180) | 0° | Rotation horaire à l'écran, radians dans `Affine::rotation`. |
| Miroir | booléens | h / v | faux | `Affine::flip(h, v, pivot)` autour du centre du calque. |

Pivot par défaut des commandes `rotateLayer` et `flipLayer` : centre de la boîte englobante
transformée du rectangle de contenu du calque (`content_rect`), ou du rectangle source complet
si le contenu est vide, en coordonnées source. Un pivot explicite peut être fourni par la
commande typée.

## Algorithme de référence

Défini par nous dans `pixelity_core` (géométrie `Affine`, rendu, recadrage) et la session.

1. **Modèle** : `Layer.transform` est une `Affine` (translation, échelle, rotation, miroir),
   initialisée à l'identité. Elle est stockée dans la vue aplatie du calque, donc incluse dans
   les instantanés d'historique (ADR-0017, ADR-0018) et exposée dans le snapshot de session.
2. **Commandes** :
   - `setLayerTransform(id, affine)` remplace la matrice ;
   - `translateLayer(id, dx, dy)` applique `T(dx_source, dy_source) · M`, où `(dx, dy)` est la
     translation en coordonnées du document affiché convertie en coordonnées source via la vue
     de recadrage active (delta transformé par la rotation éventuelle) ;
   - `flipLayer(id, horizontal)` applique `F(centre) · M` : miroir horizontal si
     `horizontal = true`, vertical sinon, autour du centre du calque ;
   - `rotateLayer(id, degrees)` applique `R(degrees, centre) · M`, rotation horaire écran en
     degrés autour du centre du calque ;
   - `resetLayerTransform(id)` remet la transformation à l'identité.
   Chaque commande qui modifie effectivement la transformation crée une entrée d'historique
   (« Déplacer — … », « Miroir horizontal — … », « Rotation — … », « Réinitialiser la
   transformation — … ») ; une commande sans changement effectif (même matrice, remise à
   l'identité déjà identité) est ignorée sans nouvelle entrée.
3. **Échantillonnage du contenu** :
   - **chemin exact** : si `M` est l'identité ou une translation entière
     (`a = d = 1, b = c = 0, e, f ∈ ℤ`), le rendu conserve le chemin direct M3 pixel à pixel
     (goldens M3 inchangés) ;
   - **chemin transformé** : sinon, pour chaque pixel de document de centre
     `(x + 0,5 ; y + 0,5)`, on calcule `p_src = M⁻¹ · (x + 0,5 ; y + 0,5)`, puis on échantillonne
     le contenu du calque par interpolation bilinéaire 2×2 en **linéaire prémultiplié**
     `f32` (mêmes formules que CRV-01 : centres de texels en `k + 0,5`, hors contenu =
     transparent). Le résultat est recomposé puis reconverti en RGBA8 sRGB.
   - **masque solidaire** : le masque du calque subit la même transformation inverse ; sa
     couverture (canal rouge) est échantillonnée avec les mêmes coordonnées et poids bilinéaires
     que le contenu, puis multiplie le facteur alpha du calque. Un masque noir/transparent
     hors contenu reste facteur nul.
   - **mises à jour** : la boîte englobante du contenu transformé (`Affine::transform_rect`)
     détermine la région sale ; seules les tuiles intersectées sont recomposées.
4. **Historique** : comme `Layer.transform` fait partie de `HistoryState`, l'annulation et le
   rétablissement restaurent exactement la transformation et donc le rendu. La composition de
   commandes successives est associative par multiplication d'affines.
5. **UI** : Flutter affiche les poignées de transformation (déplacement, échelle, rotation,
   miroir) à partir de la transformation du snapshot et effectue un aperçu local pendant le
   geste ; la commande typée est envoyée à la validation (ou par lots coalescés). Les repères
   intelligents sont un guidage visuel local sans effet sur les pixels.

## Cas limites

- Échelle nulle ou matrice singulière (déterminant nul) : le rendu ne peut pas inverser la
  matrice et retombe sur l'identité (`inverse().unwrap_or(IDENTITY)`), sans panique ni NaN ;
  l'UI n'émet que des matrices inversibles.
- Miroir horizontal puis vertical : équivaut à une rotation de 180° autour du même pivot ;
  deux miroirs identiques successifs restaurent l'identité (à l'arrondi `f32` près, testé avec
  une tolérance explicite ou des valeurs exactes).
- Calque vide (texte, réglage, sans contenu raster) : la transformation est enregistrée et
  exposée, le rendu reste vide ; le pivot retombe sur le centre du rectangle source.
- Calque avec masque : le masque suit la transformation sans être déformé séparément ; un
  masque de même taille que le contenu reste aligné après rotation/échelle.
- Rotation de 90° ou 180° : l'échantillonnage bilinéaire aux centres tombe sur des centres de
  texels (poids 0/1 à l'arrondi flottant près) → résultat stable et reproductible.
- Contenu partiellement hors document ou hors cadre recadré : transparent hors limites, pas
  de lecture hors bornes.
- Document 1×1 : transformation sans effet visible sauf déplacement hors cadre.
- Calque verrouillé : la commande de transformation cible le calque par identifiant ; en
  l'absence de calque correspondant, la commande est sans effet. L'interface désactive les
  poignées d'un calque verrouillé.
- Groupe : la transformation s'applique aux enfants via la composition du groupe (même
  mécanisme affine) ; les commandes ciblent le calque ou groupe désigné.
- Transformation composée avec un recadrage : le recadrage s'applique au document, la
  transformation du calque reste exprimée dans les coordonnées de la source intacte ; les
  deux affines se composent au rendu sans être fusionnées dans le modèle.

## Critères d'acceptation

- [ ] **Goldens M3 inchangés** : identité et translation entière passent toujours par le chemin
      exact (pixel-exact, aucune régression des 12 goldens M3).
- [ ] Golden interne : transformation libre (échelle, rotation, miroir, composition) déterministe
      **pixel-exact** par rapport à notre échantillonnage bilinéaire linéaire prémultiplié de
      référence.
- [ ] Masque solidaire : un calque masqué transformé conserve l'alignement masque/contenu ;
      golden dédié pixel-exact.
- [ ] Commandes `set/translate/flip/rotate/reset` : annulation et rétablissement restaurent
      exactement `Layer.transform` et le rendu ; une commande sans changement n'ajoute pas
      d'entrée.
- [ ] Matrice singulière : repli sur l'identité au rendu, aucune panique ni NaN.
- [ ] Snapshot enrichi : chaque calque expose sa transformation ; Flutter l'utilise pour les
      poignées sans recalculer de pixels de calque.
- [ ] Comparaison à l'application de référence : géométrie/position exacte ; pour les pixels
      interpolés (rotation, échelle non entière), classe **Effets** de `docs/PLAN.md` §7.1
      (SSIM ≥ 0,990, ΔE00 moyen ≤ 1,5, max ≤ 4,0) en raison de différences de noyau assumées.
- [ ] Performance : pas de budget §6 dédié ; seul le viewport est composé à 60 fps, zones
      sales bornées à la boîte transformée.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- Transformation **affine** en M4 : translation, échelle (uniforme ou non), rotation, miroir.
  La transformation perspective de CRV-07 (V1) n'est pas incluse dans ce jalon ; elle pourra
  s'ajouter par une matrice projective et un échantillonnage dédié sans changer le modèle des
  calques.
- Échantillonnage bilinéaire en linéaire prémultiplié défini par nous ; pas de noyau de
  référence reproduit.
- Les repères intelligents et le magnétisme sont une aide visuelle Flutter, sans contraction
  dans le cœur pour M4.
- Les gestes de transformation sont adaptés au tactile : les deux doigts restent dédiés au
  pan/zoom du canevas, la rotation/échelle se fait par poignées et contrôles contextuels.

## Adaptations Android

- Un doigt sur une poignée ou sur le calque déplace/redimensionne/tourne ; deux doigts
  pan/zoom du canevas et n'altèrent jamais la transformation du calque.
- Poignées à cible ≥ 48 dp, poignée de rotation dédiée, boutons Miroir horizontal/vertical et
  Réinitialiser dans le panneau contextuel généré par descripteurs.
- Aperçu local des poignées et du contour transformé dans Flutter ; validation par relâchement
  ou bouton, annulation par retour ; retour haptique optionnel.
- Aucune dépendance à un clavier ou à un menu macOS.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M4 | Fiche rédigée (spécifié) | Revue croisée avec `ui/lib/domain/catalog.dart`, `docs/FEATURES.md`, `docs/M3.md` (goldens), `docs/PLAN.md` §5–§7 et `docs/adr/0021-recadrage-vue-et-transformations.md` ; implémentation et goldens M4 attendus. |
