# PNT-02 — Gomme

- Statut : implémenté
- Domaine : peinture
- Cible : MVP
- Jalon : M4

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:brushes — https://support.apple.com/guide/pixelmator-pro/pixdcaa7cd75/mac | 2026-12-14 | Guide v5.0 : outil gomme avec taille, dureté, opacité et restauration de pixels (reformulé). |
| SRC-02 | `ui/lib/domain/catalog.dart` (catalogue UI interne) | 2026-12-14 | Descripteur `erase` : taille 1..500 px défaut 60, dureté 0..1 défaut 0,6, opacité 0..1 défaut 1, bascule « Restaurer les pixels » défaut 0 ; presets « Gomme douce » et « Gomme nette ». |

Aucune capture de l'application de référence n'a été ouverte pour cette fiche.

## Intention

Effacer (réduire l'alpha) localement sur le calque actif avec une trace continue, réactive à la
pression et à l'inclinaison, en respectant la sélection active et en restant réversible par un
seul niveau d'annulation par geste.

## Comportement attendu

- Entrées : mêmes `PointerSample` et pipeline de geste que le pinceau, `BrushSettings` avec
  `eraser = true`, contenu du calque actif, sélection active éventuelle.
- Sorties : alpha des pixels du calque actif réduit dans les tuiles touchées ; couleur RGB
  conservée (en stockage RGBA8 droit) ; zones sales bornées aux touches.
- Non destructif : oui au sens historique — une entrée par geste, restauration exacte de
  l'alpha antérieur à l'annulation.
- Interaction avec : sélection active (limite aussi l'effacement), historique, gomme par
  couleur (PNT-06, hors M4), peinture (PNT-01), verrouillage/invisibilité du calque.

## Paramètres

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| `size` | curseur | 1..500 | 60 | 1 | px | Diamètre nominal des touches. |
| `hardness` | curseur | 0..1 | 0,6 | 0,01 | % | Dureté radiale du profil. |
| `opacity` | curseur | 0..1 | 1 | 0,01 | % | Plafond d'effacement du trait. |
| `flow` | moteur | 0..1 | 1 | — | — | Défaut moteur défini par nous pour la gomme. |
| `spacing` | moteur | 0,01..2 | 0,08 | — | × diamètre | Défaut moteur défini par nous. |
| `pressure_sensitivity` | moteur | 0..1 | 0,6 | — | % | Même réponse que le pinceau. |
| `smoothing` | moteur | 0..1 | 0,1 | — | % | Même stabilisation exponentielle, valeur par défaut plus réactive. |
| `tilt_sensitivity` | moteur | 0..1 | 0 | — | % | Inclinaison neutre par défaut pour la gomme. |
| `blend` | moteur | Normal | Normal | — | — | La gomme réduit l'alpha ; elle n'utilise pas de mode de fusion couleur. |
| `erase` | booléen | vrai | vrai | — | — | Sélectionne le mode gomme. |
| `restore` (« Restaurer les pixels ») | bascule | 0 / 1 | 0 | — | — | Contrôle du catalogue conservé pour la parité UI ; voir différences assumées. |

## Algorithme de référence

La gomme réutilise exactement le module pur `pixelity_core::paint`, les formules de
stabilisation, d'interpolation des touches, de pression, d'inclinaison, de profil radial
`smoothstep`, d'accumulation et de clipping par la sélection de `PNT-01-pinceau.md`. Seules
changent la composition sur la base et l'écriture :

1. **Accumulation** : identique au pinceau ; la couverture de chaque touche vaut
   `inc = flow × k_p × profil(q) × couverture_sélection / 255`, accumulée en source-over
   (`a_new = a + inc × (1 − a)`).
2. **Effacement** : pour chaque pixel touché, `e = min(1, accum × opacity)`. L'alpha du pixel de
   base est réduit par `a' = round(a × (1 − e))`. En stockage RGBA8 sRGB droit, seul l'alpha est
   mis à jour et les canaux RGB non prémultipliés sont conservés ; le rendu applique la
   réduction en linéaire prémultiplié. Si l'alpha tombe à 0, le pixel devient transparent. La
   couleur de premier plan n'est pas utilisée.
3. **Zones sales, tuiles, transaction** : identiques au pinceau — seules les tuiles touchées
   sont clonées/recalculées ; `begin_gesture` / `update_gesture` / `end_gesture` produisent
   une seule entrée d'historique par geste ; l'annulation restaure la base exacte.
4. **Verrouillage** : un calque verrouillé ou non raster est ignoré au démarrage du trait, sans
   mutation.

## Cas limites

- Effacer sur un pixel déjà transparent (`a = 0`) : aucun changement ; si tout le geste est
  sans effet, pas d'entrée d'historique.
- `opacity = 0` ou `flow = 0` : aucun pixel modifié.
- Selection vide ou couverture nulle : aucun pixel modifié.
- Effacer avec opacité partielle sur alpha partiel : `a' = round(a × (1 − e))`, jamais négatif.
- Pression absente ou nulle : normalisée à 1 (souris) ; pression très faible bornée à 0,05.
- Inclinaison : ellipse orientée identique au pinceau si `tilt_sensitivity > 0` (défaut 0 pour
  la gomme).
- Geste interrompu par un second doigt : annulé sans entrée d'historique.
- Masque de calque présent : la gomme agit sur le **contenu** du calque ; le masque n'est pas
  modifié par la gomme (outil de masque distinct).
- Document 1×1 : alpha réduit selon `e`.
- Très grand pinceau au bord : empreinte tronquée au document.

## Critères d'acceptation

- [ ] Golden interne : sortie du moteur **pixel-exacte** sur mires alpha (couverture 0, 128,
      255), dureté, flux, opacité, pression, inclinaison et sélection.
- [ ] Comparaison perceptuelle à l'application de référence : classe **Retouche** de
      `docs/PLAN.md` §7.1 — SSIM ≥ 0,970, ΔE00 moyen ≤ 2,5, max ≤ 6,0.
- [ ] La couleur RGB non prémultipliée des pixels partiellement effacés est préservée ; seul
      l'alpha change (pixel à alpha 0 devenant transparent).
- [ ] Un seul niveau d'annulation par geste ; annulation/rétablissement exacts.
- [ ] Zones sales bornées aux touches ; aucune tuile hors zone invalidée.
- [ ] Performance : trait 2048² à 60 fps, input-to-photon ≤ 50 ms (`docs/PLAN.md` §6, DoD M4) ;
      entrées 120 Hz consommées sans retard.
- [ ] Preview et rendu final identiques ; aucun pixel calculé dans Flutter.
- [ ] Aucun libellé de marque dans l'interface.

## Différences assumées

- La bascule « Restaurer les pixels » du catalogue est conservée pour la parité de la barre
  d'outils mais n'a pas d'effet propre en M4 : la gomme réduit uniquement l'alpha et
  l'annulation du geste restaure les pixels effacés. Une restauration sélective active
  nécessiterait une copie de référence dédiée, hors décision M4.
- La gomme par couleur (PNT-06) est hors M4.
- L'accumulation et le profil radial sont partagés avec le pinceau et définis par nous ; pas
  de reprise d'un algorithme ou d'une ressource propriétaire.
- La gomme n'altère pas les canaux RGB stockés ; le rendu linéaire prémultiplié applique la
  réduction d'alpha au moment de la composition.

## Adaptations Android

- Un doigt ou stylet gomme ; deux doigts pan/zoom ; un second doigt pendant le trait annule le
  geste.
- Stylet S-Pen / USI : pression et inclinaison transmises comme pour PNT-01 ; doigt/souris :
  pression 1, inclinaison 0.
- Curseur gomme affiché localement par Flutter à la taille réelle ; panneau contextuel généré
  par descripteurs, cibles ≥ 48 dp.
- Retour haptique optionnel à la validation ; aucun geste combiné requis.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| 2026-12-14 | M4 | Fiche rédigée (spécifié) | Revue croisée avec `ui/lib/domain/catalog.dart`, `docs/FEATURES.md`, `docs/PLAN.md` §5–§7 et `docs/adr/0020-moteur-pinceau-transactions.md` ; implémentation et goldens/benchmarks M4 attendus. |
