# ADJ-13 / ADJ-14 / ADJ-15 / ADJ-18 — Presets, copier/coller des réglages, avant/après et histogramme

- Statut : implémenté et validé (presets personnalisés et copier/coller portés par l'UI, non persistés)
- Domaine : couleur
- Cible : V1
- Jalon : M5

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:adjustment-presets — https://support.apple.com/guide/pixelmator-pro/adjustment-presets/mac | 2026-12-14 | Guide v5.0 : enregistrement et réutilisation de réglages favoris sous forme de presets (reformulé). |
| SRC-02 | G:histograms — https://support.apple.com/guide/pixelmator-pro/histograms/mac | 2026-12-14 | Guide v5.0 : histogramme des canaux rouge, vert, bleu et de la luminance, mis à jour à la demande (reformulé). |
| SRC-03 | `docs/FEATURES.md` §4 (ADJ-13, ADJ-14, ADJ-15, ADJ-18) | 2026-12-14 | ADJ-13 presets propres (G:adjustment-presets) ; ADJ-14 copier/coller des réglages (source O) ; ADJ-15 comparaison avant/après (source O) ; ADJ-18 histogramme (G:histograms). |
| SRC-04 | `ui/lib/domain/session.dart` et `core/pixelity-core/src/histogram.rs` | 2026-12-14 | Contrat M5 : `previewBypass` / `setPreviewBypass(bool)`, `computeHistogram()` asynchrone, `Histogram` à 256 classes R/V/B/luminance, pixels transparents ignorés. |
| SRC-05 | `docs/PLAN.md` §5 (M5) et §6 (budget) | 2026-12-14 | Périmètre M5 : presets, avant/après, histogrammes ; sliders en preview ≥ 30 fps. |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Capitaliser sur des réglages validés en les enregistrant comme presets personnels, les
transférer d'un calque à l'autre, comparer instantanément l'image avec et sans réglages, et
lire la distribution des tonalités et des couleurs sans altérer le document.

## Comportement attendu

- Entrées : pile de réglages/calques de réglage, valeurs de contrôles (`ControlStore`,
  propriétaires `adj:<instance>`), calque actif, sélection éventuelle, flag d'aperçu
  `previewBypass`, demande d'histogramme.
- Sorties : liste de presets propres et application en une commande ; presse-papiers interne
  de réglages typé ; rendu de viewport contourné ou normal ; `HistogramData` à 4 tableaux de
  256 compteurs.
- Non destructif : oui — presets et collage créent/modifient des calques de réglage sans
  réécrire les pixels ; les paramètres sont inclus dans l'historique. Le contournement
  avant/après et l'histogramme sont des états/calculs de vue, jamais des mutations persistées
  du document.
- Interaction avec : calques de réglage (LYR-10), copier/coller des réglages, historique,
  comparaison avant/après, rendu CPU/GPU, preview/final, sélection et masques exclus des
  copies.

## Paramètres

### Presets propres (`ADJ-13`)

Aucun contrôle de catalogue dédié. Modèle de données défini par nous :

| Champ | Type | Contrainte | Remarque |
|---|---|---|---|
| `version` | entier | 1 | Version de schéma du preset. |
| `id` | chaîne | unique | Identifiant stable généré par la session. |
| `name` | chaîne | non vide, longueur bornée (1..80) | Nom choisi par l'utilisateur ; pas de preset fourni par défaut. |
| `items` | liste | 1..N | Suite ordonnée d'ajustements : `{ adjustment_id, numbers, choices }` (dérogations de contrôles uniquement, défauts du descripteur implicites). |

### Copier/coller des réglages (`ADJ-14`)

| Champ | Type | Contrainte | Remarque |
|---|---|---|---|
| Portée | presse-papiers interne | session | Non consommé par le presse-papiers système Android. |
| Contenu | `CopiedSettings` v1 | liste ordonnée | Identifiants d'ajustement + dérogations de contrôles ; aucun pixel, masque, opacité ni nom de calque. |
| Collage | commande | un calque cible | Remplace ou crée les calques de réglage liés avec de nouveaux identifiants d'instance. |

### Comparaison avant/après (`ADJ-15`)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `previewBypass` | booléen de session | faux / vrai | faux | Vrai = tous les réglages sont contournés pour l'affichage. État de vue non historique. |
| Déclenchement | appui maintenu ou bascule | — | — | Libellé accessible « Avant / Après ». |

### Histogramme (`ADJ-18`)

| Nom | Type | Plage | Défaut | Remarque |
|---|---|---|---|---|
| `red`, `green`, `blue` | tableaux d'entiers | 256 classes (`u32`) | 0 | Comptage des pixels par valeur sRGB 8 bits droite. |
| `luma` | tableau d'entiers | 256 classes (`u32`) | 0 | Luminance Rec. 709 des valeurs sRGB 8 bits, arrondie. |
| Demande | action asynchrone | à la demande | — | `computeHistogram()` ; pas de mise à jour continue obligatoire. |

## Algorithme de référence

Défini par nous, côté session/cœur Rust ; Flutter ne calcule ni presets ni histogramme à
partir des pixels.

1. **Presets propres (`ADJ-13`)** : la session maintient une liste ordonnée de presets
   appartenant à l'utilisateur (`version`, `id`, `name`, `items`). « Enregistrer le preset »
   capture depuis le calque actif (calque de réglage unique ou pile de réglages sélectionnée)
   les `adjustment_id` et les dérogations de `ControlStore` de leurs propriétaires
   `adj:<instance>` ; les valeurs non dérogées restent implicites (défauts du descripteur).
   Les 6 presets du catalogue UI sont des presets propres définis par nous ; aucun preset de
   la référence ni asset tiers n'est livré. « Appliquer un preset » insère au-dessus du
   calque cible (ou en tête de pile si aucun calque cible) une
   instance et un calque de réglage par élément, dans l'ordre du preset, avec de nouveaux
   identifiants `adj-N` / `l-M` et les dérogations recopiées sous leurs nouveaux
   propriétaires ; l'opération est une **unique entrée d'historique** « Preset — <nom> ».
   Renommer/supprimer un preset modifie la liste (sans toucher aux calques déjà créés) ;
   appliquer un preset ne supprime jamais les réglages existants. Un presse-papiers ou fichier
   externe de presets n'est pas importé en M5 (persistance M6).
2. **Copier/coller des réglages (`ADJ-14`)** : « Copier les réglages » capture depuis le
   calque actif (ou la sélection de calques de réglage, dans l'ordre de la pile) une structure
   `CopiedSettings v1` : liste d'éléments `{ adjustment_id, numbers, choices }` ; seules les
   dérogations explicites sont copiées, jamais les pixels, masques, opacités, modes de fusion,
   noms ni transformations. La copie ne modifie pas le document et ne crée pas d'entrée
   d'historique. « Coller les réglages » sur un calque cible :
   - si la copie contient un seul élément et que le calque cible est un calque de réglage du
     même `adjustment_id`, ses dérogations de contrôles sont remplacées par celles de la copie
     (les champs absents reviennent aux défauts du descripteur) et son instance conserve son
     identifiant ; même nom, même position, opacité/masque/blend inchangés ;
   - sinon, un nouveau calque de réglage et une nouvelle instance `adj-N` / `l-M` sont créés
     au-dessus du calque cible pour chaque élément, avec de nouvelles clés de contrôles
     `adj:<nouvelle instance>` ;
   - l'opération est une unique entrée d'historique « Coller les réglages ». Un presse-papiers
     vide ou un identifiant d'ajustement inconnu ne modifie rien (erreur/ignorance typée sans
     entrée). Coller deux fois produit deux jeux d'instances distinctes (aucun partage de
     propriétaire de contrôles).
3. **Comparaison avant/après (`ADJ-15`)** : le booléen de session `previewBypass` (état de
   vue) est pris en compte lors de la construction du `DocModel` de viewport : si vrai, la
   liste des opérateurs de réglage résolus est vide (tous les calques de réglage et instances
   de réglage sont contournés) ; les calques raster, groupes, masques, transformations et
   effets non concernés restent inchangés. Le « avant » est donc la composition sans aucun
   réglage, le « après » la composition normale. Le basculement n'écrit ni dans l'historique,
   ni dans les contrôles, ni dans les calques ; il invalide/étiquette seulement le cache et la
   révision de vue pour forcer un rendu (la révision du document, elle, ne change pas). Au
   relâchement d'un appui maintenu ou au rebasculement, `previewBypass = false` restaure le
   rendu exact antérieur. L'export et les opérations de document utilisent toujours l'état
   « après » (contournement ignoré).
4. **Histogramme (`ADJ-18`)** : calcul **à la demande** sur la frame composée RGBA8 sRGB
   droite du document, à résolution native (après conversion du profil du document vers la
   sortie sRGB), dans l'état affiché courant, `previewBypass` compris. Pour chaque pixel du
   tampon, si `A = 0` il est ignoré ; sinon on incrémente `red[R]`, `green[V]`, `blue[B]`, et
   `luma[round(0,2126·R + 0,7152·V + 0,0722·B)]` où `R, V, B ∈ 0..255` sont les valeurs
   **encodées sRGB 8 bits** (et non linéarisées). Les pixels partiellement transparents sont
   comptés une fois avec leur couleur droite, sans pondération par alpha. Les quatre tableaux
   contiennent `u32` compteurs ; leur somme vaut le nombre de pixels d'alpha non nul. Le calcul
   est pur, déterministe, sans entrée d'historique et sans mutation ; il peut être annulé ou
   remplacé par une demande plus récente (dernière demande gagnante). Une image entièrement
   transparente ou vide renvoie quatre tableaux nuls. L'interface affiche les courbes à partir
   de ces compteurs, sans recalcul pixel côté Dart.

## Cas limites

- Presets : nom vide → refus ; doublons de noms autorisés avec identifiants distincts ou
  suffixe automatique (choix UI), l'identifiant reste la clé ; preset vide → refusé ;
  application sur document sans calque cible → insertion en tête ; suppression d'un preset
  n'affecte pas les calques déjà appliqués ; preset contenant un réglage inconnu (version
  future) → application refusée sans mutation partielle.
- Copier/coller : presse-papiers vide → collage sans effet ; calque source verrouillé →
  copie autorisée (lecture seule) ; calque cible verrouillé → collage refusé ; copie d'un
  calque sans réglage → presse-papiers vide ; IDs de contrôles inconnus dans la copie →
  ignorés avec avertissement sans panique ; collage inter-documents reporté (la copie reste
  interne à la session/document en M5).
- Avant/après : bascule pendant un rendu en cours → le rendu périmé est abandonné ou
  remplacé par la nouvelle génération ; bascule sans aucun réglage → rendu identique sans
  erreur ; appui maintenu interrompu par un changement d'outil → `previewBypass` remis à faux ;
  l'état n'est jamais sérialisé ni restauré par undo/redo.
- Histogramme : document 1×1 → un seul pixel compté dans chaque tableau (ou zéros si
  transparent) ; document 12 MP → compteurs jusqu'à 12 millions (< `u32`) ; pixels
  totalement transparents exclus, alpha partiel inclus comme documenté ; demande pendant un
  rendu → réponse sur la révision disponible ou annulation propre, jamais de données
  partielles ; frame de viewport réduite : le calcul porte sur la résolution native du
  document, pas sur un aperçu sous-échantillonné.
- Presets/copie avec valeurs non finies : bornées aux plages du descripteur ou ramenées aux
  défauts avant stockage.

## Critères d'acceptation

- [ ] Presets : enregistrement puis application restituent exactement les paramètres
      (dérogations) sur de nouveaux calques/instances ; une application = une entrée
      d'historique réversible ; aucun preset fourni par défaut ; rename/delete sans effet sur
      les calques.
- [ ] Copier/coller : la copie ne modifie ni calque ni historique ; le collage crée de
      nouveaux propriétaires `adj:<instance>` sans partage ; collage sur même type de réglage
      remplace exactement les contrôles ; undo restaure l'état antérieur octet pour octet
      (hors identifiants internes non observables).
- [ ] Avant/après : `previewBypass = true` produit exactement le rendu du document sans aucun
      réglage (comparaison pixel-exacte avec une version où les calques de réglage sont
      désactivés) ; `false` restaure exactement le rendu normal ; aucune entrée d'historique,
      révision de document inchangée ; l'export ignore le contournement.
- [ ] Histogramme : tests unitaires sur mires (noir, blanc, gris, couleur pure, alpha nul,
      alpha partiel) conformes aux formules ci-dessus ; somme des classes R/V/B/luma = nombre
      de pixels d'alpha non nul ; tableau nul pour image transparente ; résultat identique
      entre deux appels pour la même frame.
- [ ] Preview et rendu final cohérents ; aucun calcul de pixels côté Flutter ; undo/redo ne
      touche pas `previewBypass`.
- [ ] Performance : histogramme 12 MP calculé à la demande dans le budget d'une opération
      d'analyse (ordonne de grandeur ≤ 200 ms côté Rust, consigné au benchmark M5) ; bascule
      avant/après sans recalcul complet inutile au-delà du cache invalidé ; preview ≥ 30 fps.
- [ ] Aucun libellé de marque dans l'interface ; libellés « Presets », « Copier les
      réglages », « Coller les réglages », « Avant / Après », « Histogramme ».

## Différences assumées

- Les presets sont **propres à l'application et à l'utilisateur** : 6 presets du catalogue
  définis par nous et des presets personnalisés en mémoire UI ; aucun preset de la référence,
  aucun import/export externe en M5 (la persistance est prévue en M6). La référence propose
  des presets intégrés tiers et un partage Mac↔iPad ; c'est hors périmètre clean-room.
- ADJ-14 et ADJ-15 ont pour source `O` (hors documentation publique) : leurs comportements
  (presse-papiers typé interne, remplacement/création selon le calque cible, contournement
  global de tous les réglages par `previewBypass`, appui maintenu ou bascule) sont **définis
  par nous**.
- La comparaison avant/après ne fait pas de vue scindée ni de curseur de séparation en M5 :
  elle contourne l'ensemble des réglages pour la vue, sans modifier le document ; les effets
  et réglages d'outils ne sont pas contournés.
- L'histogramme est calculé sur les valeurs sRGB 8 bits encodées (luminance Rec. 709 sur les
  valeurs encodées) et ignore seulement les pixels d'alpha nul, sans pondération par alpha ni
  écrêtage logiciel ; l'histogramme est celui de la sortie affichée, pas de l'espace linéaire
  interne.
- L'histogramme est calculé à la demande sur la résolution native, pas en continu ; une
  version temps réel sur aperçu réduit pourra être étudiée ultérieurement.

## Adaptations Android

- Presets et copier/coller accessibles depuis le panneau des réglages et le menu contextuel
  des calques, avec cibles ≥ 48 dp ; le collage s'applique au calque sélectionné ou en tête de
  pile ; retour haptique léger optionnel à l'application.
- Avant/après : bouton ou appui maintenu sur une icône dédiée du canevas/panneau ; le geste
  ne doit pas entrer en conflit avec un glissement d'outil : l'appui maintenu démarre après un
  délai court et le relâchement restaure, annulation si un second doigt survient.
- Histogramme : panneau repliable généré par descripteur, calcul asynchrone avec indication de
  chargement discret ; ne bloque jamais les gestes du canevas.
- Mode tablette : panneau unique à droite (ADR-0014) ; thème sombre par défaut ; aucun libellé
  ni ressource de marque.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M5 | Validé (presets, avant/après, histogramme ; copier/coller côté UI) | `core/pixelity-app/tests/m5_adjustments.rs` (6 tests : apply atomique 1 entrée, invalidation `adj:`, `previewBypass`, profil + undo, retrait, profil après création) ; `core/pixelity-core/src/histogram.rs` (5 tests lib : vide/transparent, RGB/luminance, alpha partiel, octets résiduels, normalisation) + test acteur `histogramme_sur_petit_document` ; FFI `ajustements_m5_via_le_pont`, `histogramme_m5_via_le_pont` ; Dart `ui/test/ffi_session_test.dart` (« M5 : réglage avec contrôles, contournement et profil », « M5 : histogramme sur un petit document ») ; UI `ui/test/m5_adjustments_test.dart` (presets, preset personnalisé, copier/coller, histogramme après changement de profil avec anti-rebond, état vide) et `ui/test/m5_editor_test.dart` (anti-rebond 16 ms, badge Avant, absence de filtre Dart) ; `scenario_canonique_courbe_en_s_sur_calque_masque`. Notes : 6 presets propres dans le catalogue + presets personnalisés en mémoire UI ; copier/coller par presse-papiers statique Dart (`AdjustmentClipboard`) via `SetNumber`/`SetChoice`, pas de commande de session atomique `CopiedSettings` ni d'historique dédié par mutation de contrôle ; `previewBypass` sans entrée d'historique ; histogramme acteur sur `render_document` (sans génération de démo), UI anti-rebond 200 ms ; `MockSession.computeHistogram` synthétique déterministe. |
