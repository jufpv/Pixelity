# Modèle — fiche de spécification

> Copier en `docs/analysis/specs/<ID>.md`, un fichier par fonctionnalité de `FEATURES.md`.
> Une fiche est écrite **avant** l'implémentation et mise à jour après validation.

```markdown
# <ID> — <Nom de la capacité>

- Statut : à spécifier | spécifié | implémenté | validé | écart assumé
- Domaine : <documents | calques | sélections | couleur | effets | retouche | peinture | vecteur | texte | recadrage | IA | UI | plateforme>
- Cible : MVP / V1 / V2
- Jalon : M?

## Sources

| Réf | Lien | Consulté le | Ce qui a été observé |
|---|---|---|---|
| SRC-01 | G:<slug> | AAAA-MM-JJ | <état, libellé, plage> |
| SRC-0x | app | AAAA-MM-JJ | capture `reference/...` (hors dépôt, sha256 court) |

## Intention

Ce que l'utilisateur cherche à accomplir, en une ou deux phrases. Pas de description d'UI.

## Comportement attendu

- Entrées : <type de calque, sélection active, espace colorimétrique…>
- Sorties : <résultat perceptuel, type de données>
- Non destructif : oui / non — <mécanisme>
- Interaction avec : <masques, groupes, modes de fusion, historique>

## Paramètres

| Nom | Type | Plage | Défaut | Pas | Unité | Remarque |
|---|---|---|---|---|---|---|
| | | | | | | |

## Algorithme de référence

Formule, espace de travail (linéaire/sRGB), ordre des opérations, gestion de l'alpha,
comportement aux bornes. Préciser ce qui est **défini par nous** faute d'information publique.

## Cas limites

- Valeurs extrêmes, image 1×1, alpha 0, sélection vide, calque verrouillé, très grande image…

## Critères d'acceptation

- [ ] Golden : SSIM ≥ …, ΔE00 moyen ≤ …, max ≤ …
- [ ] Performance : … ms sur 12 MP
- [ ] Comportement identique en preview et en rendu final
- [ ] Undo restaure exactement l'état antérieur

## Différences assumées

Ce qui diverge volontairement de la référence (plateforme, ergonomie tactile, périmètre),
et pourquoi.

## Adaptations Android

Gestes, contrôles, tailles de cible, retour haptique, mode tablette.

## Vérification

| Date | Jalon | Résultat | Preuve |
|---|---|---|---|
| | | | |
```
