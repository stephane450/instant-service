# Référence technique des alertes Energy

Le guide utilisateur est [Gérer les alertes Energy](../energy/ENERGY_ALERTS.md).

## Types de regles

Toutes les regles sont configurees dans `alert_rules` sur un compteur et utilisent le
meme registre durable, le meme historique, le meme journal et le meme acquittement.

| Metrique | Valeur surveillee | Unite du seuil |
| --- | --- | --- |
| `consumption_rate` | Debit moyen du compteur sur une fenetre glissante | Unite du compteur par heure |
| `unaccounted_rate` | Debit du parent moins celui de ses sous-compteurs directs | Unite du compteur par heure |
| `consumption` | Quantite consommee sur une fenetre glissante ou depuis le debut de journee | Unite du compteur |
| `index_decrease` | Baisse entre deux index cumulatifs successifs, ponderee par `unit_per_count` | Unite du compteur |

`comparison` vaut `above` (maximum, strictement superieur) ou `below` (minimum,
strictement inferieur). `for_ms` impose un maintien continu de la condition. Une
valeur normale ou une fenetre inexploitable remet ce maintien a zero avant declenchement.
`cooldown_ms` limite les nouveaux episodes apres rearmement. `recovery_threshold`,
facultatif, introduit une hysteresis : retour au seuil ou en dessous pour un maximum,
au seuil ou au-dessus pour un minimum. Ce seuil détermine le retour à la normale
et donc la clôture de l'épisode. Le maintien ne retarde pas cette clôture.
Le cooldown est mesuré depuis le déclenchement précédent, pas depuis sa clôture.

`period` vaut `{ "kind": "rolling" }` ou
`{ "kind": "calendar_day", "timezone": "Europe/Paris", "check_after_ms": 64800000 }`.
Une fenetre glissante utilise `window_ms`. Une journee civile utilise le fuseau IANA
de la regle et les bornes locales de minuit ; elle peut durer 23 ou 25 heures.
`check_after_ms` indique une heure locale depuis minuit, pas une duree depuis minuit UTC.
Avant cette heure, la condition journaliere n'est pas evaluee. Pour un minimum, choisir
une heure pertinente, par exemple 18 h, afin de ne pas declencher au debut de journee.
Une heure inexistante au changement d'heure est decalee a la premiere minute locale
valide ; une heure ambigue utilise sa premiere occurrence.

Exemple : compteur configure en litres, plus de 10 L depuis le debut de la journee,
maintenu pendant une minute :

```json
{
	"id": "water-daily-maximum",
	"name": "Plus de 10 L dans la journee",
	"metric": "consumption",
	"comparison": "above",
	"threshold": 10,
	"period": { "kind": "calendar_day", "timezone": "Europe/Paris", "check_after_ms": 0 },
	"window_ms": 120000,
	"for_ms": 60000,
	"cooldown_ms": 0,
	"enabled": true
}
```

Pour un minimum de 10 L controle a partir de 18 h, utiliser `comparison: "below"`
et `check_after_ms: 64800000`. Pour les dernieres 24 heures, utiliser une periode
`rolling` et `window_ms: 86400000`. Il n'y a aucune conversion implicite d'unite :
pour un compteur en metres cubes, 10 L correspondent a un seuil de `0.01`.

Une baisse d'index est un evenement immediat : `for_ms: 0`, `comparison: "above"`,
periode `rolling`, sans hysteresis. `threshold: 0` signale toute baisse ; un seuil
positif permet une tolerance. Seuls les compteurs cumulatifs acceptent ce type.
La reprise de croissance ne cloture pas l'incident : l'operateur valide explicitement
le nouvel index observe. Cette validation ne remplace pas l'acquittement.

## Cycle de vie

Une occurrence correspond a un episode. La condition active et l'acquittement sont
independants. Acquitter ne termine pas une anomalie en cours. Un retour a la normale
termine l'occurrence, meme si elle n'a pas ete acquittee. Le depassement suivant cree
une nouvelle occurrence, non acquittee, soumise au cooldown de la regle.

L'occurrence conserve les noms, parametres, valeur et unite au declenchement. L'heure
de declenchement est celle de la mesure historique qui satisfait la temporisation ;
l'heure de detection correspond au traitement par le serveur. Le journal conserve
declenchement, retour a la normale, acquittement et cloture administrative.

Une regle desactivee/supprimee, une regle modifiee ou une source de mesure modifiee
termine l'episode ouvert avec un motif distinct du retour a la normale. Le changement
d'un sous-compteur participant a une regle de residual est egalement detecte.
Les occurrences historiques ne sont pas supprimees.

Une occurrence journaliere ouverte est cloturee a la fin de sa journee avec le motif
`period_ended`, distinct du retour a la normale. Apres une interruption,
sa date de fin reste celle de la periode d'origine.
La validation d'un incident d'index est journalisee avec le motif `index_validated`,
l'operateur authentifie et son commentaire facultatif.

## Historique, interruptions et sauvegarde

Le registre est conserve dans `project/data/energy/alerts.sqlite`. Les alertes et
leur journal restent disponibles apres redemarrage et lorsque Historian est desactive.
Dans ce dernier cas, le panneau indique que l'evaluation est desactivee.

Apres une interruption, les mesures historiques encore disponibles permettent de
rattraper les episodes intermediaires. Les donnees perdues par retention ne peuvent
pas etre reconstituees. Un rattrapage trop important est signale comme indisponible.
Des donnees insuffisantes interrompent la temporisation de declenchement, mais ne
terminent pas une alerte deja active.

Si le registre est indisponible, une erreur est affichee. Toutes les occurrences
sont conservees sans purge automatique : surveiller l'espace disque.

Pour sauvegarder a chaud, utiliser l'API de sauvegarde SQLite ou `VACUUM INTO` avec
l'outil SQLite. Ne pas copier uniquement le fichier `.sqlite` pendant que le serveur
fonctionne : des transactions validees peuvent encore se trouver dans le fichier WAL.
Une sauvegarde a froid doit se faire apres arret propre du serveur.



## API et droits

| Route | Droit | Usage |
| --- | --- | --- |
| `GET /api/energy/alerts` | `energy.view` ou `energy.view_public` | Derniere occurrence des regles configurees, projection sans identite/commentaire operateur |
| `GET /api/energy/alerts/history` | `energy.view` | Occurrences durables |
| `GET /api/energy/alerts/{id}/journal` | `energy.view` | Journal d'une occurrence |
| `GET /api/energy/alerts/health` | `energy.view` | Etat de l'evaluateur et regles sans donnees |
| `GET /api/energy/alerts/public` | `energy.view` ou `energy.view_public` | Historique public pagine, compteur total et sante sans details techniques |
| `POST /api/energy/alerts/{id}/acknowledge` | `energy.view` et `energy.acknowledge_alerts` | Acquittement |
| `POST /api/energy/alerts/{id}/validate-index` | `energy.view` et `energy.acknowledge_alerts` | Validation du nouvel index et cloture d'un incident de baisse |

L'historique accepte `meter_id`, `active`, `acknowledged`, `from_ms`, `to_ms`, `limit`
et `offset`. Les dates filtrent l'heure de declenchement, bornes incluses. Tri par
declenchement decroissant puis identifiant ; limite par defaut 100, maximum 500.
La pagination par offset peut se decaler si de nouvelles occurrences arrivent.
La route publique accepte les memes filtres et retourne `events`, `total`,
`active_count` et `health`. Aucun commentaire, identite operateur, journal prive,
parametre de regle ou detail d'erreur de stockage n'y est expose.

La vue occupant garde une seule ligne de synthese au-dessus des consommations. Le
bouton de liste ouvre un dialogue avec deux vues accessibles au clavier, En cours
et Historique. Les lignes de detail sont repliees par defaut. L'historique propose
30 jours, 90 jours ou toute la periode et une pagination de 30 occurrences. Aucun
acquittement ne peut etre effectue depuis cette vue.

L'acquittement accepte `{ "comment": "Controle effectue" }` ou `{}`. Le commentaire
est facultatif et limite a 2000 caracteres. L'auteur est exclusivement celui de la
session authentifiee. Un second acquittement ne modifie ni l'auteur ni le commentaire
initial. Identifiant absent : 404 ; droit absent : 403 ; stockage indisponible : 503.

La validation d'index accepte le meme corps JSON. Elle est idempotente pour une
occurrence deja cloturee, meme si une nouvelle baisse a cree un autre episode.
Elle renvoie 409 si l'occurrence ne concerne pas une baisse d'index ou n'est pas
l'incident actif du compteur. Elle ne modifie pas l'acquittement.

Le nouveau droit doit etre attribue explicitement aux profils operateurs existants
dans la console de gestion des droits. Aucun profil existant n'est elargi automatiquement.
