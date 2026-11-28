# Holidays

`Holidays` est le template intégré qui définit **quelles dates suivent un régime particulier**. Un `StateScheduler` associé définit **quels états appliquer à quelles heures**. Plusieurs plannings peuvent partager le même calendrier.

## Configurer un calendrier

1. Déclarez une instance globale de `Holidays` dans le projet IS.
2. Associez-la au planning avec `chauffage.set_holidays(fermetures)`.
3. Dans **Planning → Gérer les jours fériés**, sélectionnez le planning lié et renseignez les dates ou les récurrences. Enregistrez le calendrier.
4. Dans le planning, ouvrez **Périodes spéciales** pour définir les plages fériées. Si vous voulez une dérogation horaire qui rend ensuite la main, utilisez plutôt **Exceptions horaires** avec le calendrier `Holidays` associé.

Une modification du calendrier partagé s'applique aux plannings qui le référencent. Associez le calendrier lors de l'initialisation du projet si le lien est configuré depuis IS. Enregistrez séparément le calendrier et le planning.

## Exemple concret avec un StateScheduler

L'atelier fonctionne en **Confort** le lundi de 8 h à 18 h. Le lundi 5 janvier 2026 est une fermeture prévue. Ce jour-là, le chauffage utilise **Hors-gel** de 10 h à 12 h. En dehors des plages, l'état courant revient à **Réduit**, l'état par défaut.

Exécutez cette configuration une première fois sur des instances vides.

```is
global atelier {
    fermetures: Holidays;
    chauffage: StateScheduler;
}

function main() {
    fermetures.add_date("2026-01-05");
    chauffage.set_holidays(fermetures);

    chauffage.add_state(0, "Réduit", "#4a5568", true);
    chauffage.add_state(1, "Confort", "#38a169");
    chauffage.add_state(2, "Hors-gel", "#527bbd");

    chauffage.add_interval(0, 8, 0, 18, 0, 1);
    chauffage.add_holidays_interval(0, 10, 0, 12, 0, 2, null, null);

    // Lundi ordinaire à 10 h 30 : Confort (1).
    println(chauffage.get_state_at_date(0, 10, 30, "2026-01-12"));
    // Lundi férié à 10 h 30 : Hors-gel (2).
    println(chauffage.get_state_at_date(0, 10, 30, "2026-01-05"));
    // Lundi férié à midi : aucune plage fériée active (null).
    println(chauffage.get_state_at_date(0, 12, 0, "2026-01-05"));

    fermetures.save();
    chauffage.save();
}
```

Le jour vaut `0` pour lundi et `6` pour dimanche. Les deux derniers arguments de `add_holidays_interval` sont les dates de début et de fin de la plage. Ici, `null, null` applique la plage à tous les lundis reconnus comme fériés. La fin à 12 h est exclue.

Dans le planning de base, un jour férié utilise uniquement les plages fériées. Le lundi 5 janvier à midi, la plage hebdomadaire **Confort** ne s'applique donc pas. `get_state_at_date()` renvoie `null` et, si c'est l'instant courant, `get_current_state()` revient à **Réduit**. Les exceptions horaires actives sont évaluées en amont du planning de base. [Guide StateScheduler](STATESCHEDULERS.md)

## Méthodes du template Holidays

Appelez ces méthodes sur une instance, par exemple `fermetures.add_date("2026-01-05")`. Les dates passées en argument sont au format `AAAA-MM-JJ`.

| Méthode | Retour | Utilisation |
|---|---|---|
| `add_date(date: string)` | `void` | Ajoute une date fixe. Une date fixe identique n'est ajoutée qu'une fois. |
| `remove_date(date: string)` | `void` | Retire cette date fixe. Les récurrences qui couvrent la date restent applicables. |
| `clear()` | `void` | Efface les dates fixes et conserve les autres règles du calendrier. Pour vider toutes les règles, chargez un JSON avec `entries: []`. |
| `len()` | `int` | Compte les entrées à date fixe. |
| `is_empty()` | `bool` | Indique si le calendrier est dépourvu de dates fixes. Un calendrier qui contient uniquement des récurrences renvoie `true`. |
| `contains(date: string)` | `bool` | Recherche la date parmi les entrées fixes. Pour vérifier l'effet d'une règle récurrente sur un planning, interrogez le `StateScheduler` à la date voulue. |
| `to_json()` | `string` | Exporte le nom et toutes les règles, récurrences comprises. |
| `load_from_json(json: string)` | `void` | Remplace le nom et les règles de l'instance partagée. Appelez `save()` pour persister le remplacement. |
| `save()` | `void` | Enregistre le calendrier dans le fichier de configuration `<nom>.json` du répertoire des schedulers. Le nom doit être renseigné. |
| `save_to_file(path: string)` | `void` | Enregistre une copie JSON au chemin indiqué. |

## Récurrences et format JSON

Utilisez **Gérer les jours fériés** ou `load_from_json()` pour ajouter une règle récurrente. L'exemple suivant combine une fermeture ponctuelle, le 25 décembre de chaque année, tous les dimanches et le premier lundi de juin.

```json
{
  "name": "fermetures",
  "entries": [
    {"type": "fixedDate", "date": "2026-01-05"},
    {"type": "annual", "month": 12, "day": 25},
    {"type": "weekly", "weekday": 6},
    {"type": "nthWeekday", "nth": 1, "weekday": 0, "month": 6}
  ]
}
```

Pour `nthWeekday`, `nth` vaut de 1 à 5 ou `-1` pour la dernière occurrence. Un mois à `null` applique la récurrence à tous les mois. Le format prend aussi en charge `dateRange` avec des bornes inclusives, et les motifs de date `datePattern` et de semaine `monthWeek` utilisés par les calendriers importés depuis BACnet. Pour modifier un calendrier importé par script, partez de `to_json()` afin de conserver les règles déjà présentes. [Guide BACnet](../integrations/BACNET.md)
