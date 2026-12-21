# CLR-01 / CLR-02 / CLR-04 — Profils ICC, changement de profil et espace de travail linéaire

- Statut : implémenté et validé (CLR-03/05 hors M5, V2)
- Domaine : couleur
- Cible : V1 (CLR-01, CLR-02) / MVP (CLR-04)
- Jalon : M5

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:color-management — https://support.apple.com/guide/pixelmator-pro/color-management/mac | 2026-12-14 | Guide v5.0 : gestion des profils colorimétriques d'un document, espace de travail colorimétrique et conservation des couleurs lors des conversions (reformulé). |
| SRC-02 | G:change-profile — https://support.apple.com/guide/pixelmator-pro/change-profile/mac | 2026-12-14 | Guide v5.0 : changement du profil d'un document sans réécriture destructrice des calques (reformulé). |
| SRC-03 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Constante `colorProfiles` : `sRGB`, `Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Niveaux de gris` ; profil seul porté par le document, sans réglage de conversion par calque. |
| SRC-04 | `core/pixelity-core/src/color.rs`, `core/pixelity-core/src/tree.rs` | 2026-12-14 | Énumération `ColorProfile` (5 variantes), `DocModel.profile`, conversions pures `decode_rgb_to_linear_srgb` / `encode_rgb_from_linear_srgb`, tuiles RGBA8 non prémultipliées interprétées dans le profil du document. |
| SRC-05 | Documentation publique Little CMS 2 — https://www.littlecms.com/ | 2026-12-14 | Bibliothèque `lcms2` : lecture de profils ICC, transformations colorimétriques, intentions de rendu, mise en cache des transformations. |
| SRC-06 | `docs/FEATURES.md` §5 et `docs/PLAN.md` §5 (M5) | 2026-12-14 | Périmètre : profils sRGB / Display P3 / Adobe RGB, espace de travail linéaire, conversion ICC via `lcms2`, validation ΔE00 du corpus. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Afficher et éditer un document dans un espace de calcul linéaire fiable, quel que soit le profil
colorimétrique qui lui est attribué, et permettre de changer ce profil sans perdre ni réécrire
les pixels source. L'utilisateur doit pouvoir ouvrir un document étiqueté sRGB, Display P3,
Adobe RGB, ProPhoto RGB ou niveaux de gris, obtenir un rendu cohérent à l'écran et à l'export,
et revenir en arrière sur un changement de profil.

## Comportement attendu

- Entrées : `ColorProfile` du document (`DocModel.profile`, `color_space` du document), tuiles
  RGBA8 non prémultipliées encodées dans le profil du document, profils ICC externes fournis
  par l'adaptateur `pixelity-color`, échantillons linéaires prémultipliés `LinRgba`.
- Sorties : `LinRgba` (linéaire sRGB D65 prémultiplié `f32`) consommé par la composition et les
  réglages ; frame de sortie RGBA8 sRGB droit (ou profil cible pour l'export via l'adaptateur) ;
  profil courant exposé dans le snapshot ; métriques ΔE00.
- Non destructif : oui — le profil est une métadonnée du document (`DocModel.profile`,
  historique). Le changer ne réécrit jamais les tuiles ; l'annulation restaure exactement le
  profil et le rendu précédents.
- Interaction avec : composition des calques et modes de fusion (tous en linéaire prémultiplié),
  réglages (CLR-04, ADJ-*), pipette et histogramme (sortie sRGB), recadrage/transformations
  (géométrie inchangée), export/import ICC (M6), affichage grand gamut Android 13+ (CLR-05, V2),
  métriques de comparaison (ΔE00).

## Paramètres

### Profils du document (`colorProfiles`)

| Libellé | Primaires chromatiques (CIE xy) | Blanc | Transfert | Remarque |
|---|---|---|---|---|
| `sRGB` | R(0,640 ; 0,330), V(0,300 ; 0,600), B(0,150 ; 0,060) | D65 (0,3127 ; 0,3290) | OETF/EOTF sRGB IEC 61966-2-1 | Profil par défaut, identité avec le stockage historique. |
| `Display P3` | R(0,680 ; 0,320), V(0,265 ; 0,690), B(0,150 ; 0,060) | D65 | OETF sRGB | Grand gamut écran ; primaires DCI-P3, transfert sRGB. |
| `Adobe RGB` | R(0,640 ; 0,330), V(0,210 ; 0,710), B(0,150 ; 0,060) | D65 | Gamma pur `563/256 = 2,19921875` | Espace historique d'impression. |
| `ProPhoto RGB` | R(0,7347 ; 0,2653), V(0,1596 ; 0,8404), B(0,0366 ; 0,0001) | D50 (0,3457 ; 0,3585) | Gamma pur `1,8` | Adaptation chromatique D50→D65 (Bradford) vers l'espace de travail. |
| `Niveaux de gris` | — | D65 | OETF sRGB sur la luminance | Un seul canal de luminance Rec. 709 ; stocké par réplication `R = V = B`. |

Les libellés ci-dessus sont ceux de `catalog.dart` (accents compris) ; l'analyse tolère casse,
espaces et alias techniques (`srgb`, `display-p3`, `p3`, `adobergb`, `prophoto`, `gray`, `grey`).
Un libellé inconnu est rejeté avec une erreur typée, sans repli silencieux.

### Espace de travail (`CLR-04`)

| Nom | Valeur | Remarque |
|---|---|---|
| Espace de calcul | linéaire sRGB D65 | Invariant du moteur pour tous les réglages et la composition. |
| Précision | `f32` | Intermédiaires `f64` autorisés pour les multiplications matrices/transferts ; sortie `f32`. |
| Format interne | `LinRgba` | `r, g, b` prémultipliés par `a`, alpha dans `[0, 1]`. |
| Stockage des tuiles | RGBA8 droit, encodé dans le profil du document | 4 octets/pixel, aucune perte à l'import tant que le profil reste celui du document. |
| Sortie d'affichage | RGBA8 sRGB droit | Conversion depuis le linéaire de travail par l'OETF sRGB. |

## Algorithme de référence

Défini par nous, avec les formules normalisées publiques des espaces colorimétriques. Les
matrices et transferts des cinq profils du catalogue vivent dans
`pixelity_core::color::ColorProfile` (aucune dépendance ICC dans `pixelity-core`) ; la conversion de
profils ICC arbitraires est isolée dans l'adaptateur `pixelity_color` (crate `lcms2`).

1. **Décodage d'une tuile dans le profil du document** : pour un pixel `Rgba8` stocké,
   `a = A / 255`. Si `a = 0`, l'échantillon linéaire est transparent `(0, 0, 0, 0)`. Sinon,
   les composantes normalisées `c_i = C_i / 255` sont décodées par le couple
   primaires + transfert du profil (`decode_rgb_to_linear_srgb`) vers le linéaire sRGB D65,
   bornées à `[0, 1]`, puis multipliées par `a` pour former `LinRgba`. Le profil `sRGB`
   emprunte le chemin exact des tables M3 (aucune dérive sur les goldens existants).
2. **Transferts** :
   - sRGB (et Display P3) : EOTF `c ≤ 0,04045 ? c/12,92 : ((c+0,055)/1,055)^2,4` ; OETF
     inverse avec seuils `0,0031308` et `12,92` ; ces seuils sont appliqués en `f64` puis
     arrondis en `f32` ;
   - Adobe RGB : `linéaire = encodé^(563/256)` ; ProPhoto RGB : `encodé^1,8` ;
   - niveaux de gris : décodage sRGB de la luminance Repli `R = V = B` ; l'encodage recalcule
     la luminance Rec. 709 linéaire puis applique l'OETF sRGB et duplique la valeur sur les
     trois canaux (un pixel coloré stocké dans un document gris est donc ramené à sa
     luminance).
3. **Matrices** : chaque profil définit la matrice 3×3 normalisée `RGB → XYZ` à partir de ses
   primaires et de son blanc (pondération des primaires pour que `(1,1,1)` donne le blanc du
   profil), puis `XYZ → linéaire sRGB D65`. Pour ProPhoto RGB, une adaptation chromatique de
   Bradford D50→D65 est insérée entre `RGB → XYZ D50` et `XYZ → linéaire sRGB D65`. Les
   matrices inverses sont calculées par inversion exacte (déterminants non nuls) et non par
   tabulation approximative. Un blanc du profil se décode en `(1, 1, 1)` linéaire sRGB à
   l'arrondi `f32` près.
4. **Encodage et prémultiplication** : en sortie, un `LinRgba` d'alpha `a > 0` est
   dé-prémultiplié (`rgb / a`), encodé dans le profil cible, borné `[0, 1]`, quantifié en
   `u8` par `round(255 × c)`, puis l'alpha est quantifié de même. `a = 0` produit
   `Rgba8::TRANSPARENT`. Les valeurs hors gamut sont écrêtées par canal ; aucun wrap ni
   décalage de teinte n'est inventé.
5. **Adaptateur ICC (`pixelity-color`)** : pour les profils ICC externes (import M6, export vers
   un profil arbitraire, éventuellement lecture d'un profil embarqué), l'adaptateur lit les
   octets ICC avec `lcms2`, crée une transformation vers/depuis le linéaire sRGB D65 de
   travail, avec intention colorimétrique relative et compensation du point noir par défaut
   (intention perceptuelle possible pour l'export), et met en cache les transformations par
   `(empreinte du profil, intention, direction)`. `pixelity-color` est le seul crate autorisé à
   dépendre de `lcms2` (test d'architecture) ; `pixelity-core` ne contient ni ICC ni `unsafe`.
   Les cinq profils du catalogue n'ont pas besoin de `lcms2` sur le chemin chaud.
6. **Validation ΔE00** : sur un corpus synthétique déterministe (mires de primaires, rampes
   neutres 0..255, dégradés de saturation, aplats alpha, damiers, patchs de peau et de ciel,
   au moins 12 documents), on compare pour chaque profil la sortie du moteur (aller-retour
   profil → linéaire sRGB → sRGB 8 bits, et conversion croisée par `lcms2` pour sRGB/Display P3/
   Adobe RGB) à la référence CIELAB D65. La métrique est CIEDE2000 (`ΔE00`) calculée sur des
   paires sRGB 8 bits non prémultipliées, pixels totalement transparents exclus. Seuils :
   **moyenne ≤ 1,0** et **maximum ≤ 3,0**.
7. **Changement de profil de document (`CLR-02`)** : `setDocumentProfile(libellé)` met à jour
   `DocModel.profile` et l'état de session (inclus dans `HistoryState`), sans modifier aucune
   tuile. La nouvelle interprétation des échantillons est une **assignation** : les octets
   stockés sont relus dans le nouveau profil (par exemple un gris neutre reste gris neutre,
   mais des teintes saturées changent de rendu), puis convertis vers le linéaire sRGB D65 de
   travail et vers la sortie sRGB. Un changement vers le même profil est sans effet et ne crée
   pas d'entrée d'historique ; un changement effectif crée une entrée « Profil — <libellé> ».
   La conversion vers un autre profil pour l'**export** est une transformation de sortie
   distincte, qui ne change pas le profil source du document.
8. **Tuiles et sortie** : toutes les tuiles d'un même document partagent le profil du document
   (pas de profil par calque en M5). La composition lit chaque pixel via l'étape 1, applique
   modes de fusion, masques, opacités et réglages en `LinRgba`, puis la frame affichée est
   encodée en sRGB 8 bits selon l'étape 4. Sur un écran Display P3 (Android 13+, CLR-05, V2),
   la même frame linéaire pourra être encodée vers le profil de l'écran sans modifier le
   document.

## Cas limites

- Pixel totalement transparent (`a = 0`) : toujours `(0, 0, 0, 0)`, jamais de couleur fantôme
  après conversion.
- Alpha partiel : les conversions colorimétriques s'appliquent avant prémultiplication (dans
  le domaine droit) ; les erreurs d'arrondi d'alpha ne doivent pas modifier la couleur.
- Valeurs hors gamut (ex. vert Display P3 converti en sRGB) : écrêtage par canal à `[0, 1]`
  après encodage ; aucune valeur NaN ou négative en sortie.
- Blancs et noirs : `(0,0,0)` et `(1,1,1)` se décodent en noir et blanc dans tous les profils
  (aux tolérances `f32` près) ; en niveaux de gris, toute couleur est ramenée à sa luminance.
- Document 1×1, document vide : conversions définies sans accès hors bornes ; changer le profil
  d'un document vide reste réversible.
- Profil inconnu ou chaîne vide : erreur typée, profil courant conservé, aucune entrée
  d'historique.
- Profil ICC corrompu ou non pris en charge par `lcms2` : erreur de l'adaptateur remontée à
  l'appelant, aucune modification du document.
- Aller-retour de profil : profil A → B → A sur les mêmes tuiles restaure les octets d'origine
  (le changement de profil ne touche jamais les tuiles) ; le rendu intermédiaire peut différer
  car l'interprétation des valeurs a changé.
- ProPhoto RGB : le blanc D50 est adapté vers D65 ; les couleurs très saturées hors du gamut
  sRGB sont écrêtées uniquement à l'encodage sRGB, pas dans le calcul interne.
- Grandes images 12 MP : conversion pure CPU vectorisable par tuile ; pas de conversion globale
  en mémoire hors viewport/export.

## Critères d'acceptation

- [ ] Cinq profils du catalogue exposés avec les libellés exacts de `catalog.dart` ; un
      libellé inconnu renvoie une erreur.
- [ ] `pixelity-core` ne dépend pas de `lcms2` ; seul `pixelity-color` porte l'adaptateur ICC
      (test d'architecture).
- [ ] Blancs/noirs de chaque profil : `ΔE00 ≤ 1,0` entre le décodage moteur et la référence
      CIELAB D65 ; gris restaurés dans les niveaux de gris.
- [ ] Validation corpus synthétique : **ΔE00 moyen ≤ 1,0**, **maximum ≤ 3,0** pour chaque
      profil et pour les conversions croisées via `lcms2`.
- [ ] Identité sRGB conservée : golden M3 inchangés au pixel près (chemin sRGB exact).
- [ ] Changement de profil non destructif : aucune tuile modifiée octet pour octet ; annulation
      et rétablissement restaurent exactement le profil et le rendu ; changement vers le même
      profil sans entrée d'historique.
- [ ] Preview et rendu final utilisent le même décodage/encodage ; Flutter ne calcule aucune
      conversion colorimétrique de pixels.
- [ ] Performance : conversion de travail d'une frame de viewport ≤ budget pan/zoom §6 ;
      encodage d'un export 12 MP sans allocation superflue ; cache de transformations ICC
      borné.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- L'espace de travail est **linéaire sRGB D65 `f32` prémultiplié**, défini par nous, et non un
  espace large type ligne ProPhoto ou log ; ProPhoto RGB reste un profil de document encodé,
  converti vers cet espace avec adaptation Bradford D50→D65.
- Les cinq profils du catalogue UI incluent ProPhoto RGB et Niveaux de gris en plus des trois
  profils cités par `FEATURES.md` (CLR-01) : ces deux profils supplémentaires sont livrés car
  présents dans le catalogue et requis pour la cohérence de l'interface.
- Le changement de profil réalise une **assignation** (relecture des octets dans le nouveau
  profil) sans réécrire les tuiles ; la conversion destructive de pixels vers un profil cible
  n'est pas le comportement M5 et reste confinée à l'export/adaptateur ICC.
- L'encodage 16 bits et les profils embarqués par calque (CLR-03) ne sont pas traités en M5 ;
  l'interne reste `f32`, le stockage reste RGBA8.
- La sortie grand gamut écran (CLR-05) est différée en V2 (Android 13+) ; en M5 l'affichage
  est encodé sRGB, même si l'écran possède un gamut plus large.
- Le corpus ΔE00 M5 est synthétique et déterministe ; le corpus photo complet de `PLAN.md`
  §7.1 sera complété à la validation de jalon.
- `lcms2` n'est utilisé que comme adaptateur pour les profils ICC externes ; les cinq profils
  du catalogue sont implémentés par matrices/transferts purs dans `pixelity-core`.

## Adaptations Android

- Le sélecteur de profil est présenté comme une liste de choix issue du catalogue
  (`sRGB`, `Display P3`, `Adobe RGB`, `ProPhoto RGB`, `Niveaux de gris`), cibles ≥ 48 dp,
  avec un libellé explicite et une confirmation si le document possède déjà du contenu.
- Le changement de profil se fait sans blocage du thread UI : la session Rust recalcule le
  viewport visible et Flutter affiche la frame mise à jour ; pas d'aperçu colorimétrique
  calculé côté Dart.
- Sur Android 13+, l'extension grand gamut pourra réutiliser la même frame linéaire sans
  changer la spécification du document (CLR-05, V2).
- Thème sombre par défaut, retour haptique léger optionnel à la validation, aucun libellé ni
  ressource de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M5 | Validé (profils, conversion `lcms2`, espace linéaire, changement de profil réversible) | `core/pixelity-color/tests/color.rs` (7 tests : ICC valides des 5 profils, pure vs `lcms2` sRGB 0,000 / Display P3 0,005 max 0,619 / Adobe RGB 0,003 max 0,564 / ProPhoto RGB 0,004 max 0,618, aller-retour sRGB→P3→sRGB 0,058 max 0,630, alpha/transparence, erreurs, port `ColorEngine`) ; tests lib `pixelity-core` (`profil_srgb_identique_aux_fonctions_srgb`, `gris_neutres_et_luminance_rec709`, `aller_retour_profils_etendus_dans_le_gamut`, `monotonie_bornage_et_identite_des_blancs`, `conversions_profil_et_alpha_preserve`, `profil_srgb_identique_a_la_conversion_historique`, `profils_non_srgb_convertissent_les_couleurs_et_preservent_les_gris`, `profil_applique_au_chemin_bilineaire`) ; rendu CPU `core/pixelity-render-cpu/tests/m5_adjustments.rs` (`profil_couleur_transmis_au_renderer`) ; corpus `core/pixelity-render-cpu/tests/m5_color_corpus.rs` (`profils_display_p3_et_adobe_rgb_sur_le_corpus` : P3 SSIM 1,000000 ΔE00 0,0010/0,7035 ; Adobe 1,000000 0,0021/0,6676) ; golden `m5_profile_p3` (analytique SSIM 1,000000, ΔE00 0,0005/0,4906) ; session `set_document_profile_met_a_jour_modele_et_s_annule`, `profil_s_annule_aussi_apres_creation_de_document` ; FFI `ajustements_m5_via_le_pont` ; UI `ui/test/m5_adjustments_test.dart` (« le panneau Couleur change le profil du document ») ; architecture `core/pixelity-app/tests/architecture.rs` (`lcms2` confiné à `pixelity-color`). Limites : assignation non destructive sans conversion de tuiles ; sortie toujours sRGB 8 bits écrêtée hors gamut ; CLR-03 (16 bits) et CLR-05 (grand gamut) V2 ; profils ICC personnalisés import M6. |
