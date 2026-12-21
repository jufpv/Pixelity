# ADJ-01 — Balance des blancs

- Statut : implémenté (partiel — actions point gris/auto non câblées)
- Domaine : couleur
- Cible : MVP
- Jalon : M5

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:white-balance — https://support.apple.com/guide/pixelmator-pro/white-balance/mac | 2026-12-14 | Guide v5.0 : correction de la balance des blancs par température de couleur et teinte vert-magenta, avec pipette de gris et correction automatique (reformulé). |
| SRC-02 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteur `whiteBalance` : Température 2000..11000 K (défaut 6500, pas 10), Teinte −100..100 (défaut 0, pas 1), actions « Définir le point gris » et « Balance automatique ». |
| SRC-03 | `docs/FEATURES.md` §4 (ADJ-01) | 2026-12-14 | Priorité MVP, note « pipette de gris » ; la source publique est G:white-balance. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Corriger une dominante colorée d'éclairage pour retrouver des blancs et des gris neutres,
soit manuellement par température et teinte, soit en indiquant un point qui devrait être gris,
soit automatiquement sur l'ensemble de l'image.

## Comportement attendu

- Entrées : pixels RGBA8 du document interprétés dans le profil du document puis convertis en
  `LinRgba` linéaire sRGB D65 prémultiplié ; valeurs `temperature`, `tint` ; commandes d'action
  `grayPoint(x, y)` et `auto` ; provenance du document ou du calque de réglage (LYR-10).
- Sorties : mêmes pixels avec gains blancs appliqués dans l'espace de travail linéaire, alpha
  inchangé, résultat reconverti en sRGB 8 bits à l'affichage ; valeurs éventuellement mises à
  jour par les actions `grayPoint`/`auto`.
- Non destructif : oui — réglage stocké comme propriété ou calque de réglage ; aucune tuile
  n'est réécrite, l'annulation restaure exactement les paramètres et le rendu.
- Interaction avec : calque de réglage (opacité, masque, mode de fusion), historique
  (une entrée par action ou par validation de glissement), preview/final identiques, autres
  réglages dans l'ordre de la pile de calques.

## Paramètres

### Contrôles du catalogue UI (`whiteBalance`)

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `temperature` | curseur | 2000..11000 | 6500 | 10 | K | Température de l'illuminant corrigé ; 6500 K = blanc de référence D65 neutre. |
| `tint` | curseur | −100..100 | 0 | 1 | — | Axe vert-magenta ; valeur positive déplace vers le magenta, négative vers le vert. |
| `grayPoint` | action | — | — | — | — | Définit la balance à partir d'un point d'image échantillonné (paramètres `x`, `y` en pixels du document affiché). |
| `auto` | action | — | — | — | — | Estimation automatique de la balance des blancs sur l'image. |

### Paramètres internes (définis par nous)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| Point grisé | coordonnées | document affiché | — | Converti en source via la vue de recadrage, puis vers le tampon linéaire. |
| Gains blancs `g_R, g_V, g_B` | dérivés | > 0 | `(1, 1, 1)` | Calculés à partir de `temperature` et `tint` ; non éditables directement dans l'UI. |
| Échantillons auto | pixels visibles | alpha > 0, canaux non écrêtés | — | Pour l'estimation automatique ; exclusion des pixels totalement transparents. |

## Algorithme de référence

Défini par nous. Les actions `grayPoint` et `auto` ne disposent pas de formule publique :
leur comportement précis est spécifié ci-dessous.

1. **Modèle de température** : la trajectoire du corps noir est échantillonnée par la loi de
   Planck intégrée sur les fonctions colorimétriques CIE 1931 2° (360..830 nm, pas 1 nm) puis
   convertie en coordonnées CIE 1960 UCS `(u, v)`. Une table de 256 entrées entre 2000 K et
   11000 K est précalculée, interpolée linéairement en mireds pour lire `(u_T, v_T)`. Par
   convention, la température de référence 6500 K est exactement le blanc D65 de l'espace de
   travail `(x, y) = (0,3127 ; 0,3290)` : la courbe est recalée pour que `T = 6500 K` donne des
   gains identiques à `(1, 1, 1)`.
2. **Teinte** : la teinte déplace la chromaticité perpendiculairement à la trajectoire dans le
   plan CIE 1960 : `v = v_T − (tint / 100) × 0,05`, `u = u_T`. Une teinte positive abaisse `v`
   (domaine magenta), une teinte négative l'élève (domaine vert). Les coordonnées `(u, v)`
   sont reconverties en `(x, y)` puis en XYZ à luminance relative `Y = 1`, puis en linéaire
   sRGB D65 : `rgb_illum = XYZ_D65→sRGB · (X, Y, Z)`.
3. **Gains** : `g_i = rgb_D65,i / rgb_illum,i` (composantes positives, `rgb_D65 = (1, 1, 1)`),
   normalisés par un facteur scalaire `k` tel que la luminance Rec. 709 d'un blanc D65 reste
   égale à 1 :
   `k = 1 / (0,2126·g_R + 0,7152·g_V + 0,0722·g_B)` ; `g_i ← k·g_i`. À
   `temperature = 6500 K`, `tint = 0`, les gains valent exactement `(1, 1, 1)` et le réglage
   est neutre (`is_neutral = true`).
4. **Application** : pour chaque pixel `LinRgba` (prémultiplié), si `a = 0` rien n'est fait ;
   sinon les composantes droites sont `c_i = rgb_i / a`, multipliées par `g_i`, bornées à
   `[0, 1]`, puis re-prémultipliées par `a`. L'alpha n'est jamais modifié. La balance des
   blancs s'exécute avant les réglages situés au-dessus d'elle dans la pile ; au sein d'un même
   calque de réglage, elle est l'opérateur du calque.
5. **Action « Définir le point gris »** : le clic fournit un point `(x, y)` dans le document
   affiché. Le moteur échantillonne le pixel composé **sous** le calque de réglage (ou la
   composition visible si le réglage est appliqué directement), converti en linéaire sRGB
   droit. Si le pixel est transparent, noir (`Y < 1e-4`) ou non fini, l'action est sans effet
   et ne crée pas d'entrée d'historique. Sinon `s = (r, g, b)` linéaire ; on cherche sur la
   grille `temperature ∈ [2000, 11000]` pas 10 K et `tint ∈ [−100, 100]` pas 1 le couple qui
   minimise l'écart quadratique des rapports de gains logarithmiques :
   `E(T, t) = Σ_{c∈{R,V,B}} (ln g_c(T, t) − ln g_c*)²`, où `g_c*` est le gain qui neutralise
   l'échantillon (`g_R* ∝ 1/r`, `g_V* ∝ 1/g`, `g_B* ∝ 1/b`, normalisé de la même façon qu'à
   l'étape 3). En cas d'égalité, le plus petit `T` puis le plus petit `t` l'emporte. Les
   valeurs `temperature` et `tint` sont mises à jour et l'opération est enregistrée en une
   entrée d'historique « Balance des blancs — Point gris ».
6. **Action « Balance automatique »** : sur la zone visible du document sous le réglage (ou la
   composition), on moyenne en linéaire les pixels d'alpha > 0 et de canaux non écrêtés
   (`0,02 ≤ c_i ≤ 0,98`), pondérés par l'alpha. Si moins de 1 % des pixels visibles sont
   exploitables ou si la luminance moyenne est `< 1e-4`, l'action est sans effet. Sinon on
   applique l'étape 5 à la couleur moyenne (méthode « monde gris »), ce qui produit un couple
   `(temperature, tint)` dans les bornes du catalogue. L'action est une entrée d'historique
   « Balance des blancs — Automatique » ; elle ne modifie pas les pixels directement.
7. **Interface** : la pipette (`grayPoint`) passe en mode échantillonnage au clic suivant sur
   le canevas ; les actions sont générées par descripteur, sans logique colorimétrique côté
   Flutter. Les glissements continus de curseur sont coalescés en une entrée d'historique à la
   validation.

## Cas limites

- `temperature = 6500 K`, `tint = 0` : identité exacte, aucun pixel modifié.
- `temperature = 2000 K` ou `11000 K` : gains calculés aux bornes, normalisés en luminance ;
  pas de débordement ni de division par zéro (composantes de l'illuminant strictement
  positives sur la plage).
- `tint = ±100` : déplacement maximal de `∓0,05` en `v` CIE 1960, gains bornés par le même
  calcul ; écrêtage éventuel des canaux à `[0, 1]`.
- Pixel transparent, noir, blanc saturé ou hors gamut pour `grayPoint` : sans effet, pas
  d'entrée d'historique, message discret côté UI si demandé.
- Point cliqué hors document ou sur calque vide : sans effet.
- Image monochrome ou uniforme : la balance automatique neutralise la teinte moyenne si elle
  est exploitable ; sur une image 1×1 valide, le couple trouvé est déterministe.
- Image entièrement transparente ou saturée : `auto` sans effet.
- Valeurs non finies ou hors bornes envoyées par le pont : bornées à la plage du catalogue
  (`temperature`, `tint`) avant calcul ; une valeur non finie retombe sur le défaut.
- Calque de réglage masqué (masque noir) ou opacité 0 : le réglage n'a pas d'effet visible mais
  ses paramètres restent modifiables et conservés.
- Document avec profil Display P3/Adobe RGB : l'échantillonnage et l'application se font en
  linéaire sRGB de travail après décodage du profil du document.

## Critères d'acceptation

- [ ] À `temperature = 6500`, `tint = 0`, le golden est **pixel-exact** avec l'image source
      (chemin neutre sans opération).
- [ ] La neutralisation d'une mire grise éclairée par une dominante synthétique connue ramène
      le gris à un écart de chromaticité faible (ΔE00 moyen ≤ 1,0, max ≤ 3,0 sur le corpus
      synthétique) après `grayPoint` ou `auto`.
- [ ] `grayPoint` sur un pixel gris valide trouve des paramètres dans les bornes du catalogue
      et produit un pixel neutralisé (canaux égaux à l'arrondi près) ; le résultat est
      indépendant de l'ordre de création des calques au-dessus.
- [ ] `auto` est déterministe (même image, mêmes résultats), insensible aux pixels totalement
      transparents et sans effet si aucun échantillon exploitable.
- [ ] Aucune modification des pixels source ; l'alpha est strictement conservé ; undo/redo
      restaurent exactement paramètres et rendu.
- [ ] Preview et rendu final identiques ; Flutter n'applique aucun gain.
- [ ] Performance : application d'une passe sur 12 MP ≤ budget réglage §6 (≤ 300 ms) ;
      curseur en preview ≥ 30 fps sur le viewport visible ; actions `grayPoint`/`auto` bornées
      en temps (grille déterministe, échantillonnage borné).
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- Le modèle de température/teinte (trajectoire du corps noir CIE 1960, déplacement de teinte
  de ±0,05 en `v`, normalisation de luminance) est **défini par nous** : la référence ne publie
  pas ses formules exactes, seule la sémantique des contrôles est documentée.
- Les actions `grayPoint` et `auto` sont définies par nous : recherche déterministe sur la
  grille des paramètres du catalogue pour le point gris, méthode « monde gris » avec exclusion
  des pixels écrêtés pour la balance automatique. Pas de détection sémantique de surface grise
  ni d'apprentissage.
- L'action `grayPoint` échantillonne un pixel unique (et non une moyenne de zone) ; aucune
  moyenne 3×3 n'est imposée en M5.
- La balance des blancs est appliquée dans l'espace de travail linéaire sRGB D65, pas dans un
  espace log ou caméra dédié.
- Le corpus de validation est synthétique en M5 ; les photos sous licence libre rejoindront la
  validation complète ultérieure.

## Adaptations Android

- Un appui sur « Définir le point gris » active une pipette plein canevas ; le toucher suivant
  sur l'image échantillonne le point (cible tactile ≥ 48 dp pour le bouton, loupe ou réticule
  local en Flutter pour viser sans déplacer l'image). Deux doigts restent réservés au pan/zoom
  et annulent la pipette si besoin.
- Température et teinte sont des curseurs générés par descripteur, avec retour à 6500 K / 0
  accessible par double-toucher ou bouton de réinitialisation ; libellés et unités issus du
  catalogue.
- Retour haptique léger optionnel après échantillonnage ou balance automatique ; thème sombre
  par défaut ; aucun texte ni libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M5 | Opérateur température/teinte validé ; actions `grayPoint`/`auto` non câblées | `core/pixelity-core/tests/adjustments.rs` (`descripteurs_et_defauts_du_catalogue`, `defauts_neutres_et_non_neutres`, `balance_des_blancs_chaud_froid_et_teinte`, `alpha_transparence_et_pixels_transparents`) ; couverture des 18 réglages et neutralité dans `core/pixelity-render-cpu/tests/m5_color_corpus.rs` ; golden `m5_exposure_wb` (balance des blancs chaud/teinte) ; UI `ui/test/m5_adjustments_test.dart` (18 tuiles, panneau Réglages). Limite : les lignes d'action `grayPoint`/`auto` appellent `runToolAction`, qui ne traite pas les propriétaires `adj:`/`draft:` — aucun effet moteur en M5 ; pas de référence analytique ΔE00 dédiée pour `whiteBalance` (formule livrée simplifiée à gains linéaires chaud/froid et teinte, voir `docs/M5.md` §6). |
