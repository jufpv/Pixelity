# ADJ-08 / ADJ-09 / ADJ-10 / ADJ-11 / ADJ-12 — Mélangeur de canaux, noir et blanc, remplacement de couleur, inversion, LUT 3D

- Statut : implémenté (partiel — LUT sans fichier : identité ; chargement M6)
- Domaine : couleur
- Cible : V2 (ADJ-08, ADJ-10, ADJ-12) / V1 (ADJ-09, ADJ-11)
- Jalon : M5

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:channel-mixer — https://support.apple.com/guide/pixelmator-pro/channel-mixer/mac | 2026-12-14 | Guide v5.0 : mélangeur de canaux avec pondération R/V/B pour chaque canal de sortie et option monochrome (reformulé). |
| SRC-02 | G:monochrome — https://support.apple.com/guide/pixelmator-pro/monochrome/mac | 2026-12-14 | Guide v5.0 : conversion noir et blanc avec pondérations par canal et virage coloré dosable (reformulé). |
| SRC-03 | G:remove-replace-color — https://support.apple.com/guide/pixelmator-pro/remove-replace-color/mac | 2026-12-14 | Guide v5.0 : remplacement d'une couleur cible par une couleur de remplacement avec tolérance et adoucissement (reformulé). |
| SRC-04 | G:invert — https://support.apple.com/guide/pixelmator-pro/invert/mac | 2026-12-14 | Guide v5.0 : inversion par canal (RVB, R, V, B, Alpha), mode de fusion et opacité (reformulé). |
| SRC-05 | G:lut — https://support.apple.com/guide/pixelmator-pro/lut/mac | 2026-12-14 | Guide v5.0 : application de tables de correspondance 3D aux formats `.cube` et `.3dl`, intensité et interpolation (reformulé). |
| SRC-06 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteurs `channelMixer`, `monochrome`, `colorReplace`, `invert`, `lut` et leurs plages/défauts exacts. |
| SRC-07 | `docs/FEATURES.md` §4 (ADJ-08..ADJ-12) | 2026-12-14 | Périmètres et priorités ; notes `.cube`, `.3dl` pour ADJ-12. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Disposer des réglages colorimétriques avancés d'une image : recombiner les canaux, produire un
noir et blanc téinté, remplacer une plage de couleur, inverser tout ou partie des canaux avec
un mode de fusion, et appliquer une LUT 3D externe — le tout de manière non destructive,
déterministe et compatible avec les calques de réglage.

## Comportement attendu

- Entrées : `LinRgba` linéaire sRGB D65 prémultiplié, paramètres du réglage, LUT chargée
  (ou absence de LUT), éventuelle opacité/masque/blend de calque de réglage.
- Sorties : tampon linéaire prémultiplié modifié, alpha selon le réglage (inchangé sauf canal
  Alpha d'`invert`), métadonnées du réglage conservées dans l'instance/calque et l'historique.
- Non destructif : oui — aucune tuile n'est réécrite ; annulation/rétablissement exacts.
- Interaction avec : pile de calques de réglage, modes de fusion (inversion), masques,
  presets, comparaison avant/après, preview/final, chargement de fichier LUT différé à M6.

## Paramètres

### `channelMixer` — Mélangeur de canaux

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `output` | choix | Rouge, Vert, Bleu | Rouge | — | — | Ligne de la matrice éditée ; le cœur stocke une matrice 3×3 complète, identité par défaut. |
| `red` | curseur | −2..2 | 1 | 0,01 | % (affichage) | Poids de l'entrée rouge pour le canal de sortie sélectionné. |
| `green` | curseur | −2..2 | 0 | 0,01 | % (affichage) | Poids de l'entrée verte. |
| `blue` | curseur | −2..2 | 0 | 0,01 | % (affichage) | Poids de l'entrée bleue. |
| `monochrome` | bascule | 0 / 1 | 0 | — | — | `1` : la ligne sélectionnée est appliquée identiquement aux trois canaux de sortie (image neutre). |

### `monochrome` — Noir et blanc

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `red` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Décalage ajouté au poids luma rouge de base `0,2126`. |
| `green` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Décalage ajouté au poids luma vert de base `0,7152`. |
| `blue` | curseur | −1..1 | 0 | 0,01 | % (affichage) | Décalage ajouté au poids luma bleu de base `0,0722`. |
| `tone` | couleur | ARGB | `0xFF808080` | — | — | Couleur du virage (gris neutre par défaut). |
| `toning` | curseur | 0..1 | 0 | 0,01 | % (affichage) | Intensité du virage coloré. |

### `colorReplace` — Remplacement de couleur

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `target` | couleur | ARGB | `0x00000000` (noir) | — | — | Couleur cible ; seuls les canaux R/V/B sont utilisés (alpha ignoré, cible considérée opaque). |
| `replacement` | couleur | ARGB | `0x00000000` (noir) | — | — | Couleur de remplacement ; R/V/B seuls. Cible = remplacement ⇒ neutre. |
| `tolerance` | curseur | 0..1 | 0,2 | 0,01 | % (affichage) | Distance OKLab maximale pour un remplacement total. |
| `softness` | curseur | 0..1 | 0,3 | 0,01 | % (affichage) | Largeur de la transition douce au-delà de `tolerance`. |

### `invert` — Inversion

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `channel` | choix | RVB, Rouge, Vert, Bleu, Alpha | RVB | — | — | Canal(s) inversé(s). |
| `blend` | choix | 27 modes de `blendModes` | Normal | — | — | Mode de fusion du résultat inversé sur l'original. |
| `opacity` | curseur | 0..1 | 1 | 0,01 | % (affichage) | Opacité de l'effet d'inversion. |

### `lut` — LUT 3D

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `file` | action | `.cube`, `.3dl` | — | — | — | Sélection d'un fichier ; **chargement différé à M6**. En M5, sans LUT chargée, réglage neutre. |
| `intensity` | curseur | 0..1 | 1 | 0,01 | % (affichage) | Mélange entre l'image d'entrée et le résultat de la LUT. |
| `interpolation` | choix | Trilinéaire, Tétraédrique | Trilinéaire | — | — | Méthode d'interpolation entre les nœuds de la grille 3D. |

### Réglages du catalogue UI sans ML en M5

Ces quatre descripteurs du catalogue (`denoise`, `deband`, `colorMatch`, `superResolution`) ne
correspondent pas à des entrées de `FEATURES.md` §4 mais sont livrés dans le catalogue UI ; en
M5 ils ont un comportement déterministe simple, sans modèle.

#### `denoise` — Débruitage

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `luminance` | curseur | 0..1 | 0,2 | 0,01 | % (affichage) | Force du débruitage de luminance. |
| `chroma` | curseur | 0..1 | 0,3 | 0,01 | % (affichage) | Force du débruitage de couleur. |
| `detail` | curseur | 0..1 | 0,7 | 0,01 | % (affichage) | Préservation des contours et détails fins. |
| `engine` | choix | Rapide, Qualité, IA locale | Rapide | — | — | `IA locale` est un alias déterministe de `Qualité` en M5 (aucun modèle). |

#### `deband` — Débanding

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `strength` | curseur | 0..1 | 0,5 | 0,01 | % (affichage) | Force du lissage des bandes. |
| `preserveDetail` | curseur | 0..1 | 0,6 | 0,01 | % (affichage) | Protection des contours et du détail fin. |

#### `colorMatch` — Correspondance de couleurs

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `source` | action | image source | — | — | — | Sélection d'une image source ; différée à M6. Sans source en M5 : identité documentée. |
| `strength` | curseur | 0..1 | 0,7 | 0,01 | % (affichage) | Intensité du transfert lorsque la source sera disponible. |
| `method` | choix | Statistiques, Histogramme, Points de contrôle | Statistiques | — | — | Méthode prévue ; paramètre conservé en M5. |

#### `superResolution` — Super résolution

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `factor` | choix | ×1,5, ×2, ×3, ×4 | ×1,5 | — | — | Facteur d'agrandissement prévu. |
| `denoise` | bascule | 0 / 1 | 1 | — | — | Réduction du bruit associée (prévue M8). |
| `face` | bascule | 0 / 1 | 1 | — | — | Amélioration des visages (prévue M8). |
| `engine` | choix | Local (recommandé), Serveur | Local (recommandé) | — | — | Serveur hors périmètre M5 ; aucun appel réseau. |

## Algorithme de référence

Défini par nous. Sauf mention contraire, le tampon est dé-prémultiplié (`c = rgb / a`), traité
en linéaire sRGB D65, borné `[0, 1]` par canal, puis re-prémultiplié ; `a = 0` est ignoré.

1. **Mélangeur de canaux (`channelMixer`)** : matrice `M` 3×3 de lignes `[Rout, Vout, Bout]`,
   identité par défaut. L'UI édite la ligne choisie par `output` avec `(red, green, blue)`.
   En mode couleur : `[R', V', B'] = M·[R, V, B]` en linéaire. En mode `monochrome = 1` :
   soit la ligne active `w = (red, green, blue)` ; `R' = V' = B' = w·[R, V, B]`, borne final
   `[0, 1]`. Comme le descripteur par défaut vaut `(1, 0, 0)`, une activation de
   `monochrome` sans réglage copie le canal rouge ; l'UI propose à l'activation le triplet
   luma `(0,2126 ; 0,7152 ; 0,0722)` sans modifier les bornes ni les défauts du descripteur.
   Alpha inchangé.
2. **Noir et blanc (`monochrome`)** : poids effectifs
   `w_R = 0,2126 + red`, `w_V = 0,7152 + green`, `w_B = 0,0722 + blue`. Luminance brute
   `g = clamp(w_R·R + w_V·V + w_B·B, 0, 1)` (aucune normalisation pour préserver la
   signification des curseurs ; des poids négatifs sont autorisés). Virage : la couleur
   `tone` est convertie en linéaire (`t`), de luminance `L_t = Y(t)`. Si `L_t > 1e-4`, la
   teinte conservatrice en luminance vaut `tint(g) = clamp(g·t / L_t, 0, 1)` par canal ;
   sinon `tint(g) = (g, g, g)`. Résultat `lerp((g, g, g), tint(g), toning)`. À
   `toning = 0`, le résultat est le gris neutre `(g, g, g)` ; avec `tone = 0xFF808080` (gris
   neutre), le virage est neutre quelle que soit l'intensité. Alpha inchangé.
3. **Remplacement de couleur (`colorReplace`)** : convertir le pixel et la cible en OKLab.
   Distance euclidienne `d = ||OKLab(c) − OKLab(cible)||` (l'écart noir/blanc vaut 1 dans
   OKLab). Poids : `w = 1` si `d ≤ tolerance` ; `w = 0` si `d ≥ tolerance + softness` ; sinon
   `w = 1 − smoothstep(0 ; 1 ; (d − tolerance) / max(softness, 1e-6))` (transition douce).
   Si `softness = 0`, la bascule est binaire au seuil `tolerance`. La couleur de remplacement
   `r_lin` est modulée par la luminance du pixel pour conserver l'ombrage :
   si `Y_cible > 1e-4`, `r_adapté = clamp(r_lin · Y_pixel / Y_cible, 0, 1)`, sinon
   `r_adapté = r_lin` (où `Y_*` est la luminance Rec. 709 linéaire de la cible ou du pixel).
   Résultat `lerp(c, r_adapté, w)`. Alpha inchangé. Cible = remplacement ⇒ identité exacte.
4. **Inversion (`invert`)** : on calcule la version inversée du pixel en domaine encodé sRGB
   (droit) : `e_i = OETF_sRGB(c_i)`, puis `e_i' = 1 − e_i` pour le(s) canal(aux) choisi(s) et
   `e_i' = e_i` sinon, reconverti en linéaire `c_i' = EOTF_SRGB(e_i')`. Pour `channel = Alpha`,
   l'alpha inversé est `a' = 1 − a` et les canaux couleur restent inchangés. Le pixel inversé
   est ensuite composé sur le pixel original avec le mode de fusion `blend` (parmi les 27
   modes documentés de `pixelity_core::blend`) et l'opacité `opacity` (facteur sur l'alpha
   source de l'effet), en linéaire prémultiplié. `opacity = 0` est l'identité ; `blend = Normal`
   et `opacity = 1` remplacent le résultat par l'inversion. Alpha final cohérent avec le mode de
   fusion.
5. **LUT 3D (`lut`)** :
   - **Absence de LUT** : sans table chargée (cas M5, chargement de fichier différé à M6),
     l'opérateur est neutre (`is_neutral = true`), aucun pixel n'est modifié, mais les
     paramètres `intensity` et `interpolation` sont conservés et persistés.
   - **Formats** : `.cube` texte avec directives `TITLE` (ignorée), `LUT_3D_SIZE N` (entier
     `2 ≤ N ≤ 256`), `DOMAIN_MIN` / `DOMAIN_MAX` optionnels (triplets, défaut `0 0 0` /
     `1 1 1`), puis `N³` lignes `r g b` dans `[0, 1]`, ordre rouge le plus rapide, puis vert,
     puis bleu. `.3dl` : sous-ensemble défini par nous — ligne de taille `N` éventuelle ou
     nombre de nœuds déduit, triplet entier `R V B` par nœud ordonné rouge le plus rapide ;
     valeurs divisées par la plage déclarée (max 1023 ou 4095 selon les données, sinon 16 bits
     maximal) ; les variantes non reconnues sont rejetées avec une erreur typée sans remplacer
     la LUT précédente.
   - **Évaluation** : le pixel linéaire est converti en sRGB encodé droit `e ∈ [0,1]³`, puis
     normalisé dans le domaine `u = clamp((e − DOMAIN_MIN) / (DOMAIN_MAX − DOMAIN_MIN), 0, 1)`.
     Coordonnées grille `g = u·(N−1)`, indices `i = floor(g)` bornés `N−2`, fractions
     `f = g − i`.
     - **Trilinéaire** : interpolation entre les 8 nœuds `(i + δr, j + δv, k + δb)` avec les
       poids `(1−f_c)` / `f_c` par axe (8 produits).
     - **Tétraédrique** : les 6 tétraèdres déterminés par l'ordre des fractions `f_r, f_v, f_b` ;
       sélection du tétraèdre correspondant puis combinaison barycentrique des 4 sommets
       (ex. si `f_r ≥ f_v ≥ f_b` : `c000 + f_r(c100−c000) + f_v(c110−c100) + f_b(c111−c110)`).
     La sortie encodée `e_lut` est bornée `[0,1]`, reconvertie en linéaire, et le résultat est
     `lerp(c, e_lut_lin, intensity)`. `intensity = 0` est l'identité exacte. Alpha inchangé.
6. **Débruitage (`denoise`, M5 déterministe sans ML)** : séparation luminance linéaire `Y` et
   chrominance dans OKLab (`a, b`). Le débruitage de luminance est un filtre bilatéral
   déterministe de rayon `1 + round(2·luminance)` (rayon 1..3, fenêtre carrée), poids spatial
   gaussien `σ_s = 1 + 2·luminance` et poids de portée `σ_r = 0,03 + 0,25·(1 − detail)`, le
   résultat étant mélangé à l'original par le facteur `luminance` (0 = identité). Le
   débruitage de chroma est un flou gaussien séparable de `σ_c = 0,5 + 2,5·chroma` sur les
   canaux OKLab `a, b`, mélangé par `chroma`. La composante `L` reste celle de la luminance
   filtrée ; conversion inverse OKLab → linéaire, borne `[0,1]`. Moteurs : `Rapide` =
   rayon 1 (formules ci-dessus) ; `Qualité` = rayon 2 ; `IA locale` = identique à `Qualité`
   en M5 (aucun inférence/modèle). Alpha inchangé.
7. **Débanding (`deband`, M5 déterministe)** : travail sur la luminance encodée sRGB `E`.
   Gradient local `G = |E(x+1,y) − E(x−1,y)| + |E(x,y+1) − E(x,y−1)|` (borné 0..1), facteur
   de bord `e = clamp(G / 0,05, 0, 1)`. Flou gaussien séparable de `σ_d = 0,8 + 4·strength`
   sur `E`. Poids de lissage par pixel
   `w = strength·(1 − preserveDetail·e)` ; `E' = lerp(E, E_flou, clamp(w, 0, 1))`. Ajout
   d'un tramage ordonné déterministe 2×2 de Bayer `B(x,y) ∈ {0, 0,25, 0,5, 0,75}` :
   `Δ = (B(x,y) − 0,375)·strength·(1 − preserveDetail) / 255`, puis `E'' = clamp(E' + Δ, 0, 1)`
   et reconversion linéaire. `strength = 0` est l'identité exacte. Alpha inchangé.
8. **Correspondance de couleurs (`colorMatch`, M5)** : sans image source assignée
   (`source` différée à M6), l'opérateur est **neutre documenté** : aucun pixel modifié,
   `is_neutral = true`, quels que soient `strength` et `method` ; les paramètres sont
   conservés. Comportement prévu lorsque la source existera (défini par nous) :
   `Statistiques` transfère moyenne et écart-type par canal en OKLab ; `Histogramme` applique
   une correspondance de fonctions de répartition par canal ; `Points de contrôle` applique
   une déformation par points de contrôle (interpolation monotone), le tout dosé par
   `strength` dans l'espace de travail linéaire. Aucun accès fichier n'est nécessaire en M5.
9. **Super résolution (`superResolution`, M5)** : sans modèle embarqué, l'opérateur est
   **neutre documenté** : aucune modification de pixels, aucune modification des dimensions
   du document (`factor`, `denoise`, `face`, `engine` sont conservés en l'état). `Serveur`
   n'effectue aucun appel réseau et se comporte comme une identité ; `Local (recommandé)` de
   même. L'implémentation ML/rééchantillonnage est prévue pour M8 (`PLAN.md` §5) et fera
   l'objet d'une extension de cette fiche.
10. **Neutralité et historique** : chaque opérateur à ses paramètres neutres ne modifie aucun
    pixel ; les glissements de curseur sont coalescés en une entrée d'historique. Les
    réglages sans effet en M5 (`lut` sans table, `colorMatch` sans source,
    `superResolution` sans modèle) restent des instances valides et réversibles.

## Cas limites

- Mélangeur : pondérations à `±2` → valeurs jusqu'à `±2`, écrêtage final `[0,1]` ;
  `monochrome` avec poids négatifs autorisé, borné final.
- Noir et blanc : `w_R/w_V/w_B` peuvent être négatifs (ex. `red = −1` donne `w_R = −0,7874`) ;
  résultat borné `[0,1]`, aucune normalisation cachée. `tone` très sombre (`L_t ≈ 0`) :
  virage neutre de repli. Pixel transparent inchangé.
- Remplacement : `tolerance = 0`, `softness = 0` → seuls les pixels exactement à la couleur
  cible sont remplacés ; `tolerance + softness ≥ 1` → transition couvrant tout l'espace ;
  pixel noir (`Y = 0`) : `w` calculé normalement, luminance cible nulle → remplacement direct.
  Cible `L_t` nulle → remplacement direct.
- Inversion alpha : inverser l'alpha peut rendre transparent un pixel opaque ; la
  composition avec `opacity` et le mode de fusion s'applique en prémultiplié sans lecture hors
  bornes. `blend = Traversant` est traité comme `Normal` pour un réglage (hors groupe).
- LUT : fichier vide, taille invalide, nœud manquant, valeur hors `[0,1]`, directive inconnue
  → erreur typée, LUT précédente conservée. `N = 2` → interpolation affine exacte. `DOMAIN_MIN`
  = `DOMAIN_MAX` → domaine borné par epsilon, pas de division par zéro. Pixel hors domaine →
  `u` borné `[0,1]`. `intensity = 0` → identité exacte.
- `denoise` : `luminance = chroma = 0` → identité ; `detail = 0` → filtrage maximal ;
  rayon borné 1..3 ; image 1×1 → filtres à poids unique, identité.
- `deband` : `strength = 0` identité ; `preserveDetail = 1` annule le lissage sur les bords
  détectés et le tramage ; sur aplat parfait, `E_flou = E`, tramage seul si
  `(1 − preserveDetail) > 0`.
- `colorMatch` / `superResolution` : toujours identité en M5, même avec paramètres
  non neutres ; ne créent ni dimensions ni contenu.
- Valeurs non finies : ramenées aux défauts ; plages bornées avant calcul.

## Critères d'acceptation

- [ ] Chaque opérateur à ses paramètres neutres produit un golden **pixel-exact** :
      mélangeur identité, noir et blanc avec `toning = 0` (gris Rec. 709), remplacement
      cible = remplacement, inversion `opacity = 0`, LUT sans table, `colorMatch` et
      `superResolution` toujours neutres en M5, `denoise` à 0, `deband` à 0.
- [ ] Mélangeur : produit matriciel vérifié sur des mires R/V/B ; `monochrome = 1` produit
      trois canaux égaux ; alpha inchangé.
- [ ] Noir et blanc : pondérations par défaut donnent la luminance Rec. 709 ; virage avec
      `toning = 1` conserve la luminance de chaque pixel à `10⁻⁴` près ; `tone` gris neutre
      ne colore pas.
- [ ] Remplacement : à `tolerance` couverte et `softness = 0`, les pixels cibles prennent la
      couleur de remplacement (modulée par l'ombrage) ; la transition est monotone et
      déterministe ; aucun pixel hors seuil n'est modifié.
- [ ] Inversion : canal RVB inverse les trois canaux en encodé sRGB ; canaux isolés
      n'affectent qu'eux ; `opacity` et mode de fusion respectent les formules M3.
- [ ] LUT : tests unitaires des interpolations trilinéaire et tétraédrique sur une LUT
      analytique (ex. identité `N = 2` et fonction cubique), bord du domaine et erreurs de
      parsing ; en M5, chargement de fichier non requis et opérateur neutre sans table.
- [ ] `denoise`/`deband` : déterministes, aucune dépendance ML, moteurs `IA locale` = `Qualité`
      et résultats stable tuile/pleine image ; `colorMatch` et `superResolution` identités
      exactes documentées.
- [ ] Alpha inchangé (sauf inversion Alpha) ; undo/redo exacts ; preview/final identiques ;
      aucun calcul de pixels en Flutter.
- [ ] Performance : 12 MP ≤ 300 ms par opérateur simple ; LUT évaluée par table/index sans
      allocation par pixel ; `denoise`/`deband` respectent le budget réglage §6.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- Toutes les formules non publiées (matrice/monochrome, pondérations et virage, distance
  OKLab et modulation d'ombrage, inversion en domaine encodé, algorithmes de LUT et de
  corrections) sont **définies par nous** ; la documentation publique ne décrit que les
  contrôles et leur intention.
- `ADJ-08`, `ADJ-10` et `ADJ-12` sont classées V2 dans `FEATURES.md` mais livrées dès M5
  comme opérateurs de base non ML ; le chargement de fichier LUT (`file`) et l'image source
  de `colorMatch` sont différés à M6, laissant un opérateur neutre documenté sans table/source.
- `superResolution` est en M5 une identité documentée (aucun modèle, aucune modification de
  dimensions) ; sa capacité réelle relève de M8 (`pixelity-ml`).
- `colorMatch` est en M5 une identité documentée sans source ; le comportement statistique
  décrit dans l'algorithme est l'orientation retenue pour la suite.
- `denoise`/`deband` proposent des opérateurs déterministes classiques en M5 (bilatéral,
  gaussien + tramage Bayer) et non des modèles Apple ; `IA locale` n'est pas une invocation de
  modèle en M5.
- Les contrôles de type couleur du catalogue (`target`, `replacement`, `tone`) portent une
  valeur ARGB par défaut `0` pour les deux premiers (noir des deux côtés ⇒ identité) et
  `0xFF808080` pour `tone` ; seuls les canaux R/V/B des couleurs cible/remplacement sont
  utilisés.

## Adaptations Android

- Tous les panneaux sont générés depuis les descripteurs (`channelMixer`, `monochrome`,
  `colorReplace`, `invert`, `lut`, `denoise`, `deband`, `colorMatch`, `superResolution`) ;
  cibles ≥ 48 dp, sélecteurs de canal/mode en menus ou segments, sélecteurs de couleur via
  une feuille Android native/Compose sans ressource de marque.
- L'action `file` de LUT ouvre le sélecteur de documents (SAF) à partir de M6 ; en M5, le
  bouton est présent mais l'absence de fichier laisse le réglage neutre.
- Pendant un glissement de curseur, l'aperçu utilise le viewport et l'anti-rebond Rust
  (≥ 30 fps) ; les opérations coûteuses (`denoise`, `deband`, LUT) peuvent afficher un
  indicateur discret sans bloquer l'UI.
- Mode tablette : panneau unique à droite (ADR-0014), thème sombre par défaut, retour
  haptique optionnel, aucun libellé de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M5 | Implémenté et testé ; LUT/colorMatch/superResolution en identités documentées | `core/pixelity-core/tests/adjustments.rs` (`etalonnage_et_melangeur_de_canaux`, `noir_et_blanc_virage`, `remplacement_de_couleur_doux`, `remplacement_de_couleur_ne_compare_pas_le_canal_alpha`, `inversion_alpha_et_modes`, `lut_correspondance_et_super_resolution_sans_effet`, `defauts_neutres_et_non_neutres`, `operations_spatiales_*`) ; corpus `core/pixelity-render-cpu/tests/m5_color_corpus.rs` : références analytiques `monochrome` 1,000000 / 0,0002 / 0,3588, `channelMixer` 1,000000 / 0,0003 / 0,4551, `invert` 1,000000 / 0,0000 / 0,0000, `colorReplace` 1,000000 / 0,0010 / 0,7759, couverture 18 réglages et identités ; goldens `m5_color_balance_mixer`, `m5_color_replace_invert` ; rendu CPU `core/pixelity-render-cpu/tests/m5_adjustments.rs` (`inversion_du_canal_alpha_par_un_calque_de_reglage`) ; FFI `ajustements_m5_via_le_pont` ; UI (choix de couleur, 18 réglages). Notes : `denoise`/`deband` opérateurs spatiaux par tuile (bords clampés, flou boîte, tramage haché déterministe) ; `lut` est une identité stricte sans fichier chargé (`file` non câblé, parsing M6), `colorMatch` une identité sans source (`source` M6), `superResolution` une identité sans modèle (M8) ; actions `file`/`source` inertes via `runToolAction` ; `colorReplace` compare cible/remplacement sur R/V/B (corrigé au commit `7dc9358`). |
