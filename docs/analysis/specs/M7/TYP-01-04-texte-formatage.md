# TYP-01 / TYP-02 / TYP-03 / TYP-04 — Calque texte, formatage et rendu

- Statut : implémenté (jalon M7 en cours d'implémentation)
- Domaine : texte
- Cible : V1
- Jalon : M7

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:text-basic — https://support.apple.com/guide/pixelmator-pro/pix41ee61ea3/mac | 2026-12-14 | Guide v5.0 : création d'un calque texte par un appui sur le canevas, saisie de contenu multiligne, édition du texte du calque sélectionné dans un panneau dédié (reformulé). |
| SRC-02 | G:text-characters — https://support.apple.com/guide/pixelmator-pro/pix2919203b3/mac | 2026-12-14 | Guide v5.0 : réglages de police, corps, graisse, interlettrage, interligne, ligatures et options de glyphes (reformulé). |
| SRC-03 | G:fonts — https://support.apple.com/guide/pixelmator-pro/pix53569f10f/mac | 2026-12-14 | Guide v5.0 : choix de la famille de police parmi une bibliothèque installée, recherche et application au texte sélectionné (reformulé). |
| SRC-04 | G:text-align — https://support.apple.com/guide/pixelmator-pro/pixdb383380b/mac | 2026-12-14 | Guide v5.0 : alignement gauche, centré, droite et justifié, et espacement du texte (reformulé). |
| SRC-05 | G:text-color — https://support.apple.com/guide/pixelmator-pro/pix48c86f324/mac | 2026-12-14 | Guide v5.0 : choix de la couleur du texte via le sélecteur de couleur (reformulé). |
| SRC-06 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Outil `text` : `font` (choix `Inter`, `Source Serif`, `JetBrains Mono`, `Playfair Display`, `Archivo`), `size` 6..400 px (défaut 48), `weight` [Light, Regular, Medium, Semibold, Bold, Black], `tracking` −0,1..0,5 em (défaut 0, pas 0,001), `lineHeight` 0,8..2,4 em (défaut 1,2, pas 0,01), `align` [Gauche, Centré, Droite, Justifié]. |
| SRC-07 | `core/pixelity-core/src/text.rs`, `core/pixelity-core/src/layer.rs` | 2026-12-14 | `TextData { content, font_family, font_size, font_weight, color, align, tracking, line_height, ligatures, position, max_width, path_layer_id, path_offset, path_flip, path_spacing }`, `TextAlign`, `LayerKind::Text`, `Layer.text: Option<TextData>`. |
| SRC-08 | `core/pixelity-render-cpu/src/text.rs`, `core/pixelity-render-cpu/Cargo.toml` | 2026-12-14 | Contrat `FontRegistry::bundled()/from_dir()/family_names()`, `rasterize_text_tile(&TextData, Option<&VectorPath>, TileId, doc_width, doc_height, &FontRegistry) -> Option<Tile>`, `text_to_path`, `text_bounds`, `bundled_font_count`, `TextError` ; dépendances `cosmic-text = "0.19"`, `swash = "0.2"`. |
| SRC-09 | `ui/lib/domain/models.dart`, `ui/lib/domain/session.dart`, `ui/lib/data/mock_session.dart` | 2026-12-14 | Miroir Dart `TextData` (défauts : contenu « Texte », Inter, 48 px, graisse 400, blanc, gauche, tracking 0, interligne 1,2, ligatures vraies, x/y 0, maxWidth, paramètres de tracé) ; `addTextLayer`, `updateTextLayer` ; historique « Texte — <police> » / « Modifier le texte — <nom> ». |
| SRC-10 | `docs/ARCHITECTURE.md` §3.1, §7.3, §8.1, §9 ; `docs/PLAN.md` §5 (M7), §6 ; `docs/FEATURES.md` §9 (TYP-01..04) | 2026-12-14 | Façonnage `cosmic-text` + rasterisation `swash`, polices OFL embarquées + port `FontProvider`, rendu CPU référence, DoD M7 : rendu texte à ±1 px sur 20 polices libres, panneaux flottants, cibles ≥ 48 dp. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Ajouter et mettre en forme du texte éditable dans un document : saisir un contenu multiligne
au toucher, choisir une police parmi 20 familles libres embarquées, régler corps, graisse,
couleur, alignement, interlettrage, interligne et ligatures, et obtenir un rendu typographique
fidèle, non destructif et modifiable à tout moment.

## Comportement attendu

- Entrées : outil `text` actif ; appui sur le canevas à une position document ; `TextData`
  (contenu, police, corps, graisse, couleur, alignement, interlettrage, interligne, ligatures,
  position, largeur maximale) ; calque texte sélectionné ; calque raster/vectoriel au-dessus
  duquel insérer ; événements du panneau Texte ou du champ d'édition.
- Sorties : calque `LayerKind::Text` avec `Layer.text = Some(TextData)`, rendu dans les tuiles
  de composition (rasterisé par `rasterize_text_tile`) : glyphes façonnés et rastérisés avec
  la couleur du texte, positionnés en coordonnées document, soumis aux transformations,
  masques, opacité et mode de fusion du calque comme tout autre contenu. `text_bounds`
  fournit la boîte englobante serrée du bloc ; `FontRegistry::family_names()` expose les 20
  familles embarquées.
- Non destructif : oui — le contenu et tous les paramètres typographiques sont stockés dans
  `TextData` ; aucune tuile n'est écrite de façon permanente, la rastérisation est un cache
  invalidé par révision. Le texte reste éditable après déplacement, transformation, style de
  calque ou masque.
- Interaction avec : historique (création « Texte — <police> », modification de contenu/style
  coalescée ou par commande), panneau Texte (UI-VEC), styles de calque (LYR-08 appliqués
  après le rendu du texte), masques et modes de fusion (M3), transformations de calque
  (LYR-16), texte sur tracé (VEC-06/TYP-05-06), conversion en contour (TYP-06), format natif
  `.imgn` (sérialisation M7 des données `text`), cache de tuiles et viewport.

## Paramètres

### Modèle `TextData` (défini par nous, aligné contrats Rust/Dart)

| Nom | Type | Plage | Défaut | Pas UI | Unité | Remarque |
|---|---|---|---|---|---|---|
| `content` | chaîne UTF-8 | 0..10 000 caractères | « Texte » | — | — | Multiligne ; `\n` force un retour ; `\r\n` normalisé en `\n` ; tabulations converties en 4 espaces (défini par nous). |
| `font_family` | chaîne | 20 familles embarquées | `Inter` | — | — | Nom logique exact d'une famille OFL embarquée ; famille inconnue ⇒ erreur typée `font_not_found` (ou repli documenté ci-dessous). |
| `font_size` | flottant | 6..400 | 48 | 1 | px | Corps en pixels document ; borné, non fini ⇒ défaut. |
| `font_weight` | entier | 300..900 | 400 | 100 / choix | — | Graisse numérique ; mappée sur la graisse disponible de la police (la plus proche). Choix UI : Light 300, Regular 400, Medium 500, Semibold 600, Bold 700, Black 900 (défini par nous). |
| `color` | RGBA8 | composantes 0..255 | `#FFFFFFFF` (blanc) | — | sRGB | Couleur du texte, alpha inclus ; contrôle couleur TYP-04. |
| `align` | énum | `left`, `center`, `right`, `justify` | `left` | — | — | Alignement horizontal des lignes du bloc. |
| `tracking` | flottant | −0,1..0,5 | 0 | 0,001 | em | Interlettrage ajouté entre glyphes (supplément de `tracking × font_size` px par espacement). |
| `line_height` | flottant | 0,8..2,4 | 1,2 | 0,01 | em | Hauteur de ligne = `line_height × font_size` px, mesurée de ligne de base à ligne de base. |
| `ligatures` | booléen | vrai / faux | vrai | — | — | Active les ligatures typographiques standard (`liga`, `clig`) et contextuelles ; faux ⇒ façonnage avec ces fonctionnalités désactivées. |
| `position.x`, `position.y` | flottant | document (non borné) | 0, 0 | — | px | Origine du bloc : coin haut-gauche de la première ligne de base (ligne de base de la première ligne au point `(x, y)`), dans le repère local du calque. |
| `max_width` | flottant optionnel | > 0 | `None` | — | px | Largeur maximale avant retour à la ligne automatique ; `None` = pas de retour automatique (les `\n` seuls coupent). |
| `path_layer_id`, `path_offset`, `path_flip`, `path_spacing` | — | — | — | — | — | Réservés au texte sur tracé (fiche TYP-05-06 / VEC-06). |

### Polices embarquées (20 familles OFL, liste imposée par nos soins)

| # | Famille | Style / usage | Graisses disponibles (indicatif) |
|---|---|---|---|
| 1 | Inter | Sans-serif UI/texte | 100..900 (variable ou 300..900) |
| 2 | Roboto | Sans-serif | 300..900 |
| 3 | Open Sans | Sans-serif humaniste | 300..800 |
| 4 | Lato | Sans-serif | 300..900 |
| 5 | Montserrat | Sans-serif géométrique | 300..900 |
| 6 | Poppins | Sans-serif géométrique | 300..900 |
| 7 | Nunito | Sans-serif arrondie | 300..900 |
| 8 | Raleway | Sans-serif élégante | 300..900 |
| 9 | Merriweather | Serif écran | 300..900 |
| 10 | Playfair Display | Serif display | 400..900 |
| 11 | Source Serif 4 | Serif | 200..900 |
| 12 | Libre Baskerville | Serif classique | 400, 700 |
| 13 | JetBrains Mono | Monospace | 300..800 |
| 14 | Fira Code | Monospace | 300..700 |
| 15 | IBM Plex Mono | Monospace | 300..700 |
| 16 | Space Grotesk | Sans-serif display | 300..700 |
| 17 | Work Sans | Sans-serif | 300..900 |
| 18 | DM Sans | Sans-serif | 300..900 |
| 19 | Oswald | Sans-serif condensée | 300..700 |
| 20 | Bebas Neue | Sans-serif capitales condensée | 400 |

Chaque famille est embarquée sous licence **SIL Open Font License 1.1** avec son fichier de
licence ; aucune police propriétaire, aucune extraction de police système ou de la référence.
Les fichiers sont intégrés à l'application (assets Rust du crate de rendu) et le registre
`FontRegistry::bundled()` retourne exactement ces 20 noms ; `bundled_font_count()` retourne
le nombre de familles embarquées effectivement chargées (20). La graisse demandée est
résolue vers la face la plus proche disponible (distance minimale ; à égalité, la plus
légère inférieure, sinon la plus légère) ; pas de synthèse de gras italique en M7. Le rendu
n'utilise pas les polices système (port `FontProvider` prévu pour une version ultérieure,
ARCHITECTURE §7.3).

### Paramètres de rendu (définis par nous)

| Nom | Type | Valeur | Remarque |
|---|---|---|---|
| Bibliothèque de façonnage | crate | `cosmic-text = 0.19` | Façonnage complexe, BiDi, shaping OpenType, métriques de lignes. |
| Rastériseur de glyphes | crate | `swash = 0.2` | Obtention des contours et rasterisation des glyphes à la taille demandée ; cache de glyphes. |
| Cache de glyphes | mémoire | clé `(font_id, poids, taille en 1/64 px, glyph_id, sous-pixel x/y quantifié 1/4 px)` | Glyphes en couverture alpha 8 bits ; éviction LRU bornée (ex. 32 Mio) ; préfixe partagé entre tuiles. |
| Quantisation sous-pixel | fractions | 1/4 px | Positions de glyphes arrondies au quart de pixel pour le cache ; la position réelle reçoit le décalage résiduel par translation sous-pixel du cache ou rasterisation dédiée ; erreur de position ≤ 0,25 px. |
| Hinting | booléen | désactivé | Rendu déterministe indépendant de la résolution écran ; pas de hinting natif, pas de subpixel RGB (couverture alpha uniquement). |
| Unités de composition | espace | linéaire sRGB D65 prémultiplié | Couleur du texte convertie du profil du document/ sRGB vers le linéaire, alpha = couverture × alpha de la couleur, prémultiplié, puis encodé sRGB 8 bits à la sortie. |
| Retour à la ligne automatique | règle | UAX #14 simplifié via `cosmic-text` | Coupure aux opportunités de ligne (espaces, tirets, ponctuation) ; un mot plus long que `max_width` est coupé caractère par caractère. |
| Caractères manquants | règle | repli en cascade | Glyphe absent d'une famille : chercher dans les autres familles embarquées (ordre de la liste), sinon glyphe `.notdef` ; métriques de la police choisie conservées. |

## Algorithme de référence

Défini par nous autour de `cosmic-text` et `swash` (dépendances publiques permissives) ; la
référence documente les contrôles de formatage et leur sémantique, pas les formules de
positionnement, qui sont notre spécification testable.

1. **Création au toucher** : avec l'outil Texte, un appui simple sur le canevas (sans
   glissement au-delà du seuil de 2 dp) crée un calque texte à la position document `P`
   (convertie en coordonnées locales du calque, `transform = identité`), avec les valeurs par
   défaut de `TextData` (contenu « Texte », Inter, 48 px, graisse 400, blanc, gauche,
   tracking 0, interligne 1,2, ligatures vraies, `max_width = None`), inséré au-dessus du
   calque sélectionné au même `depth` et sélectionné. Le panneau Texte s'ouvre et le champ de
   contenu reçoit le focus avec le texte par défaut sélectionné (remplacement à la frappe) ;
   sur Android le clavier virtuel s'affiche. Un appui sur un calque texte existant (hit-test
   via `text_bounds` ou cache de tuiles) le sélectionne et ouvre le panneau Texte pour
   édition ; un double-tap entre en édition de contenu. Un appui simple crée une seule
   entrée d'historique « Texte — <police> » ; l'édition du contenu au clavier met à jour le
   même calque (coalescence d'historique : les frappes continues sont regroupées en une
   entrée « Modifier le texte — <nom> » à la fermeture du champ ou après une pause de 500 ms,
   définie par nous).
2. **Normalisation** : remplacer `\r\n`/`\r` par `\n`, étendre les tabulations en 4 espaces,
   borner `content` à 10 000 caractères (troncature sûre sur frontière de graphème), borner
   `font_size` à [6, 400], `font_weight` à [300, 900], `tracking` à [−0,1, 0,5],
   `line_height` à [0,8, 2,4], `max_width > 0` ou `None` ; toute valeur non finie retombe
   sur le défaut. Une famille inconnue : `updateTextLayer`/`addTextLayer` échoue avec
   `font_not_found` (aucune mutation) ou se replie sur Inter si l'appel provient d'un document
   étranger (défini : rejet explicite pour les commandes UI, tolérance Inter pour les données
   importées avec avertissement).
3. **Façonnage (`cosmic-text`)** : pour la famille/poids résolus, construire un `FontSystem`
   avec `Attrs` (famille, poids, style normal), les réglages de fonctionnalités OpenType
   (`liga`/`clig`/`calt` activés si `ligatures = true`, `liga=0,clig=0,calt=0` sinon) et la
   métrique de ligne. Découper le contenu en paragraphes aux `\n`. Pour chaque paragraphe,
   façonner la ligne avec `ShapeLine` :
   - la largeur de référence est `max_width` si défini, sinon illimitée (pas de retour
     automatique) ;
   - `cosmic-text` produit une suite de `LayoutGlyph { glyph_id, font_id, x, y, w, x_offset,
     y_offset, advance, cluster, level }` avec positions relatives au début de la ligne (y
     ligne de base) et gestion BiDi/shaping ;
   - l'interlettrage est appliqué **après** façonnage : pour chaque glyphe d'une ligne
     (hors fin de ligne), décaler cumulativement `x` de `tracking × font_size` par frontière
     de graphe `grapheme` (les ligatures formées d'un seul glyphe ne reçoivent pas de
     tracking interne) ; le tracking s'ajoute entre glyphes, pas après le dernier, et n'est
     pas pris en compte pour la coupure de ligne automatique ;
   - la largeur logique d'une ligne est `max(avance des glyphes après tracking, 0)` ; la
     largeur du bloc est `max_width` si défini, sinon la largeur maximale des lignes ; la
     hauteur du bloc est `nb_lignes × line_height × font_size` (les lignes vides comptent).
4. **Alignement et justification** :
   - la ligne de base de la ligne `i` (0-indexée) est à
     `y_i = position.y + i × line_height × font_size` ; toutes les lignes partagent l'origine
     horizontale `x_block = position.x` ; la largeur d'alignement `W` vaut `max_width` si
     défini, sinon la largeur maximale des lignes (donc pour `left`, les lignes partent de
     `x_block`, pour `center`/`right`/`justify` la largeur de référence est `W`).
   - `left` : décalage `0` ; `center` : `(W − largeur_ligne) / 2` ; `right` :
     `W − largeur_ligne` ; `justify` : pour toutes les lignes **sauf la dernière ligne d'un
     paragraphe** (et hors ligne vide), distribuer l'espace restant `W − largeur_ligne` en
     ajoutant un supplément égal à chaque espace de la ligne (blancs définis par Unicode,
     nombre d'opportunités de coupure ; s'il n'y a aucun espace, la ligne reste alignée à
     gauche) ; la dernière ligne d'un paragraphe et les lignes terminées par `\n` sont
     alignées à gauche. `justify` sans `max_width` n'a aucun effet (aligné à gauche).
   - Position finale d'une ligne : `x_ligne = x_block + décalage`, puis chaque glyphe reçoit
     la position `(x_ligne + glyphe.x, y_i + glyphe.y)` ; le draw de chaque glyphe applique
     `x_offset`/`y_offset` internes de `cosmic-text`.
5. **Rastérisation des tuiles (`rasterize_text_tile`)** : la tuile 256² couvre
   `[tx·256, (tx+1)·256) × [ty·256, (ty+1)·256)` en coordonnées document. Pour chaque glyphe du
   layout dont la boîte débordée (ascendante/descendante de la police + offsets + marge 2 px)
   intersecte la tuile, obtenir son glyphe `swash` au corps `font_size × scale` (échelle 1:1
   en M7, cache éventuel de sous-pixel) ; convertir le contour en couverture alpha
   anticrénelée (rasterisation analytique de `swash` ou `tiny-skia` à partir des contours),
   translater au pixel document, composer la couleur :
   `a_glyphe = couverture/255 × (color.a/255)`, pixel = source-over de
   `(color.rgb × a_glyphe, a_glyphe)` en linéaire prémultiplié dans la tuile ; accumuler les
   glyphes dans l'ordre de peinture (les glyphes ne se chevauchent pas sauf débordement de
   contours/chasse, source-over standard ; le texte est une silhouette libre remplie de la
   couleur). La tuile résultat est RGBA8 sRGB non prémultipliée ; si aucun glyphe ne la
   touche, retourner `None`. Le rendu est **indépendant du découpage en tuiles** : chaque
   glyphe est dessiné avec ses coordonnées globales, de sorte que la composition par tuiles
   soit identique à un rendu plein document (pas de couture aux bords de tuiles).
   `text_bounds` calcule l'union des boîtes des glyphes (positions/ascendantes/descendantes)
   arrondie vers l'extérieur en `Rect` entier ; contenu vide ⇒ `Rect::empty()`.
6. **Cache et invalidation** : la rastérisation d'une tuile texte dépend de `TextData`, du
   chemin cible éventuel (`Option<&VectorPath>`), de la révision du `FontRegistry` et de la
   tuile. Toute modification de contenu ou de style incrémente la révision du calque /
   `DocModel.revision` et invalide les tuiles intersectant l'ancienne et la nouvelle
   boîte englobante (les glyphes d'un calque texte peuvent déborder la boîte de position) ;
   le cache de glyphes `swash` est partagé et survit aux modifications tant que la police
   reste chargée. Preview viewport et rendu final/export appellent exactement la même
   fonction de rastérisation par tuile avec la même échelle document 1:1.
7. **Édition via panneau Texte** : le panneau (UI-VEC) expose contenu (champ multiligne),
   police (liste des 20 familles avec recherche), corps, graisse, couleur, alignement,
   interlettrage, interligne, ligatures. Chaque modification transmet une commande
   `updateTextLayer` (ou `addTextLayer` lors de la création) ; les curseurs continus
   (corps, tracking, interligne) envoient des mises à jour coalescées à la cadence des frames
   et une seule entrée d'historique à la validation (relâchement) ; les changements discrets
   (police, graisse, alignement, couleur, ligatures) créent une entrée immédiate. Le nom du
   calque et le sous-titre (`<police> · <corps> px`) sont mis à jour. Le rendu de preview
   utilise la même rastérisation (pas de `TextPainter` Flutter pour le contenu de calque).
8. **Undo/redo** : chaque entrée restaure exactement `TextData`, le nom, le sous-titre et la
   sélection ; aucune tuile persistée n'est stockée dans l'historique au-delà du snapshot COW
   et du cache invalidé.

## Cas limites

- Contenu vide : calque conservé avec `content = ""`, `text_bounds` vide, aucune tuile
  rendue ; le placer/supprimer reste possible ; le nom par défaut reste « Texte ».
- Contenu d'espaces/retours uniquement : lignes vides comptées dans la hauteur du bloc
  (`line_height`), aucun pixel, pas de crash.
- Caractères spéciaux : accents français, ligatures (`fi`, `fl`, `ffi`), scripts RTL (arabe,
  hébreu via BiDi de `cosmic-text`), emoji : si la police n'a pas le glyphe, repli en
  cascade puis `.notdef` ; les familles d'emoji ne sont pas embarquées en M7 (glyphes
  manquants rendus en `.notdef`, documenté). Combinaisons diacritiques et sélecteurs de
  variation gérés par le façonnage.
- `font_size = 6` ou `400` px : rendu correct, cache de glyphes dimensionné ; à 400 px un
  glyphe peut occuper plusieurs tuiles, chacune ne rastérise que la portion utile.
- Graisse non disponible (ex. 500 demandé sur Libre Baskerville 400/700) : face la plus
  proche ; pas d'erreur.
- `font_family` inconnue : erreur typée `font_not_found` pour une commande UI (sans
  mutation) ; pour un document relu, repli Inter avec avertissement (ou erreur typée si
  strict — défini : ajout d'une entrée de diagnostic, pas de crash).
- `max_width` plus petit qu'un caractère ou qu'un espace : coupure caractère par caractère,
  largeur de ligne ≤ `max_width` (sauf glyphe indivisible), pas de boucle infinie de retour
  à la ligne (progrès garanti d'au moins un graphème par ligne).
- `max_width = None` et ligne très longue : pas de retour automatique, texte étendu sur une
  seule ligne (borné par la limite de 10 000 caractères) ; rendu par tuiles uniquement dans
  le document.
- `line_height = 0,8` : lignes qui se chevauchent verticalement (normal, les glyphes se
  composent dans l'ordre des lignes) ; `tracking` négatif : glyphes qui se chevauchent,
  composés source-over sans fusion.
- `ligatures = false` : aucune ligature `liga`/`clig`, les glyphes restent séparés avec les
  avances individuelles ; les ligatures obligatoires (`rlig` pour l'arabe par exemple)
  restent actives car nécessaires à la lisibilité (défini par nous).
- `align = justify` sur une seule ligne ou sans `max_width` : rendu identique à gauche.
- Position hors document ou négative : autorisée (le calque peut être déplacé), seules les
  tuiles intersectant le document sont rastérisées ; pas de panique pour des coordonnées
  fractionnaires ou très grandes (bornées à `f32` fini).
- Calque verrouillé : édition refusée (panneau en lecture seule ou commande ignorée), rendu
  inchangé.
- Document 1×1 : glyphes partiellement couverts, rendu anticrénelé cohérent.
- Police à charger en cas de corruption d'asset : erreur typée `font_load_failed` au
  démarrage du registre ; les autres familles restent disponibles, le diagnostic est
  remonté sans panique.
- Modification de texte pendant un rendu de viewport en cours : génération de snapshot
  ignorée côté UI (règle M4), le rendu final reflète toujours le dernier état ; pas de tuile
  mélangée.
- Texte avec `color.a = 0` : calque présent, aucun pixel visible (`None` par tuile).

## Critères d'acceptation

- [ ] **Rendu texte à ±1 px sur les 20 polices libres** : corpus de référence de 20 familles
      embarquées × chaînes de test (latin, accents français, chiffres, ligatures `fi`/`fl`,
      multiligne, alignements gauche/centré/droite/justifié, tracking/interligne variés) :
      la boîte englobante du bloc, la ligne de base et l'origine de chaque glyphe façonnées
      par notre chaîne diffèrent de la référence de façonnage `cosmic-text`/`swash` (ou des
      métriques du fichier de police) de **≤ 1 px**, et le rendu rasterisé par tuiles est
      identique bit-à-bit entre composition complète et découpage 256² (goldens pixel).
- [ ] Les 20 familles OFL listées sont effectivement embarquées (`bundled_font_count() == 20`,
      `family_names()` contient exactement les 20 noms), chacune avec licence OFL 1.1
      présente ; aucune police propriétaire ni système n'est chargée pour le rendu par défaut.
- [ ] Contenu multiligne : `\n` crée une nouvelle ligne à `line_height × font_size` ; les
      quatre alignements sont conformes (centré/droite calculés sur la largeur du bloc ou
      `max_width` ; justifié distribue les espaces des lignes non finales uniquement, sans
      toucher la dernière ligne).
- [ ] Tracking en em, interligne en em, ligatures on/off : valeurs aux bornes appliquées,
      `tracking = 0,1 em` ajoute exactement `0,1 × font_size` px entre glyphes (golden
      métrique à `1e-3` px), `ligatures = false` supprime les ligatures `fi`/`fl` ;
      taille 6..400 px et graisse 300..900 bornées.
- [ ] Couleur du texte TYP-04 : toute couleur RGBA8 (alpha inclus) est rendue fidèlement en
      composant dans l'espace linéaire prémultiplié puis sRGB 8 bits ; le golden d'une mire
      de texte blanc/noir/couleur sur fond transparent vérifie l'alpha et l'anticrénelage.
- [ ] Création au toucher : appui crée un calque texte à la position touchée, sélectionné,
      avec le panneau Texte ouvert ; nom et sous-titre corrects ; une seule entrée d'historique
      « Texte — <police> ». Édition par le panneau : chaque champ met à jour le rendu ;
      curseurs coalescés en une entrée d'historique par validation.
- [ ] Undo/redo restaurent exactement `TextData`, le nom, le sous-titre, la sélection et le
      rendu (tuiles invalidées) ; édition de contenu coalescée sans entrées parasites.
- [ ] Preview et rendu final/export identiques (même `rasterize_text_tile` par tuile) ;
      aucune couture aux frontières de tuiles ; aucun texte composé par `TextPainter` Flutter.
- [ ] Performance : rendu d'une tuile 256² contenant du texte ≤ 8 ms à chaud sur appareil
      cible (cache de glyphes) ; frappe/curseur en preview ≥ 30 fps sur viewport tablette ;
      ouverture d'un calque texte sans rechargement des polices (registre initialisé une
      fois).
- [ ] Cas limites : contenu vide, espaces seuls, `max_width` minuscule, glyphe manquant,
      famille inconnue, calque verrouillé, document 1×1, graisse indisponible : aucun crash,
      messages typés, comportements spécifiés.
- [ ] `flutter analyze` sans avertissement, tests widget du panneau Texte verts, cibles
      ≥ 48 dp, TalkBack annonce police/corps/graisse/alignement et le contenu ; aucun libellé
      de marque.

## Différences assumées

- Les 20 polices sont **embarquées** sous licence OFL et constituent la bibliothèque fermée
  de M7 ; aucune police système n'est utilisée pour le rendu de calque par défaut (le port
  `FontProvider` de l'architecture reste prévu pour plus tard). Le catalogue UI actuel
  mentionne 5 familles dont `Archivo` (absent de la liste de 20) et `Source Serif` (à
  orthographier `Source Serif 4`) : la liste du panneau Texte doit être alignée sur les 20
  familles OFL embarquées, `Archivo` retiré ou remplacé, et la recherche de police ajoutée
  pour parcourir les 20 entrées.
- Le positionnement du bloc utilise le coin haut-gauche de la première **ligne de base** à
  `(position.x, position.y)` (conforme au commentaire du contrat `TextData`) ; la hauteur
  de ligne est `line_height × font_size` de ligne de base à ligne de base. Ces conventions
  sont définies par nous, la référence ne publiant pas ses formules.
- Le façonnage est délégué à `cosmic-text 0.19` et la rasterisation à `swash 0.2`, versions
  épinglées pour la reproductibilité ; pas de hinting, pas de subpixel RGB, couverture alpha
  lissée en niveaux de gris, rendu identique écran/export. Le GPU réutilisera les glyphes en
  atlas ultérieurement (hors M7).
- Les options de glyphes avancées (stylistic sets, variantes alternatives, capitales
  petites, exposants) ne sont pas exposées en M7 : seuls les réglages du catalogue et les
  ligatures sont pilotés. Le texte reste une couleur unique par calque (pas de coloration
  par plage en M7).
- L'édition se fait via le panneau Texte (champ multiligne) et non par un curseur directement
  sur le canevas ; un double-tap sur un calque texte ouvre l'édition dans le panneau. C'est
  une adaptation tactile propre, cohérente avec les panneaux flottants de l'architecture.
- Les emoji couleur et les polices de symboles ne sont pas embarqués : les glyphes absents
  suivent la règle de repli en cascade puis `.notdef`.

## Adaptations Android

- Outil Texte dans le rail (groupe Texte, icône `title`), panneau Texte flottant unique
  (`GlassPanel`) à droite du rail : champ de contenu multiligne en haut avec compteur
  optionnel, sélecteur de police ouvrant une feuille avec recherche et aperçu de chaque
  famille, curseur Corps 6..400 px (pas 1, affichage direct de la valeur), choix de graisse
  (6 options mappées 300..900), pastille de couleur ouvrant le sélecteur de couleur,
  segments d'alignement à 4 choix (icônes + libellés accessibles), curseurs Interlettrage
  (−0,1..0,5 em) et Interligne (0,8..2,4 em), interrupteur Ligatures. Toutes les cibles
  ≥ 48 dp, curseurs à large piste tactile, thème sombre par défaut.
- Un appui sur le canevas avec l'outil Texte crée le calque et ouvre le clavier ; le champ
  reste éditable au-dessus du clavier (le panneau se repositionne ou défile sans masquer la
  ligne éditée). Un double-tap sur un texte existant ouvre le panneau pour l'éditer ; le
  déplacement du calque se fait avec l'outil Disposition/transformation (M4) ou par
  glissement hors édition (défini par nous).
- Un doigt/stylet agit ; deux doigts pan/zoom et ne modifient pas le texte (fermeture du
  clavier si une saisie est active). Retour haptique léger à la création et à la validation
  de curseur ; rotation d'écran sans perte du texte en cours ; TalkBack annonce l'outil, le
  calque texte sélectionné, les valeurs des contrôles et les modifications.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M7 | Contrats posés — implémentation et validation en cours | `core/pixelity-core/src/text.rs` (`TextData`, `TextAlign`) ; `core/pixelity-core/src/layer.rs` (`LayerKind::Text`, `Layer.text`) ; `core/pixelity-render-cpu/src/text.rs` (`FontRegistry`, `rasterize_text_tile`, `text_bounds`, `bundled_font_count` à implémenter) ; `core/pixelity-render-cpu/Cargo.toml` (`cosmic-text 0.19`, `swash 0.2`) ; `ui/lib/domain/models.dart` (`TextData`), `ui/lib/domain/session.dart` (`addTextLayer`, `updateTextLayer`), `ui/lib/data/mock_session.dart` (nom, sous-titre, historique), `ui/lib/domain/catalog.dart` (outil `text`). Restent à embarquer les 20 polices OFL et leurs licences, implémenter le façonnage/rastérisation, le panneau Texte et le corpus de validation ±1 px sur 20 polices. |
