# Copyright 2025 Stéphane Berruer
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
#

"""Organisation des pièces autour des deux circulations de chaque aile."""

from drawing import Pen, block, layer

BAY = 4.2
DEPTH = 9.1
CORE = 4.2
HALL = 3.5
HALF = CORE + HALL + DEPTH

# Chaque lot peut être isolé par aile. Les réseaux de plafond sont masqués
# à l'ouverture afin de garder un plan architectural immédiatement exploitable.
LOTS = {
    "MURS": 7, "CLOISONS": 250, "VITRAGES": 154, "PORTES": 8, "SANITAIRE": 144,
    "MOBILIER": 8, "MEDICAL": 174, "SURFACES": 8, "LOCAUX": 7, "REPERES": 154,
    "CVC": 152, "ECLAIRAGE": 32, "SSI": 12, "FLUIDES": 94, "COTES": 8,
    "STRUCTURE": 250, "MENUISERIE": 8, "COURANT-FORT": 22, "PLAFOND": 9,
}
HIDDEN = {"ECLAIRAGE", "SSI", "FLUIDES", "COURANT-FORT", "PLAFOND", "CVC"}


def register(doc, wing):
    for lot, color in LOTS.items():
        layer(doc, wing + "-" + lot, color, lot in HIDDEN)


def assemblies(doc):
    """Les cloisons ne traversent pas les seuils. Un refend est commun à deux pièces."""
    for n in (1, 2):
        w = n*BAY
        for depth, tag in ((DEPTH, "FACADE"), (CORE, "CENTRE"), (14, "GALERIE")):
            p = block(doc, f"REFEND-{tag}-{n}")
            p.box(-.075, .09, .15, depth-.18)
            p.box(-.025, .09, .05, depth-.18, True)
            # Plinthes et joints des panneaux de protection murale.
            for x in (-.105, .105):
                p.line(x, .12, x, depth-.12)
                for i in range(1, int(depth)):
                    p.line(x, i, 0, i)
            p = block(doc, f"PLAFOND-{tag}-{n}")
            for i in range(n):
                for j in range(int(depth/.6)):
                    p.put("RANG-PLAFOND", i*BAY, j*.6)
        for cm in (90, 110, 140):
            p = block(doc, f"SEUIL-{n}-{cm}")
            for a, b in ((0, .35), (.35+cm/100, w)):
                p.box(a, -.09, b-a, .18)
                p.box(a, -.045, b-a, .09, True)
                p.line(a, -.12, b, -.12)
                p.line(a, .12, b, .12)
        for cm in (210, 300, 360):
            p = block(doc, f"ALLEGE-{n}-{cm}")
            for j in range(n):
                margin = (BAY-cm/100)/2
                for x in (j*BAY, (j+1)*BAY-margin):
                    p.box(x, -.16, margin, .32)
                    p.box(x, -.09, margin, .18, True)
                    for i in range(1, round(margin/.1)):
                        p.line(x+i*.1, -.14, x+i*.1, .14)
                p.line(j*BAY, .2, (j+1)*BAY, .2)
                p.line(j*BAY, -.2, (j+1)*BAY, -.2)

    # Rangées de rangement, banquettes et paillasses communes aux services.
    for count in range(2, 13):
        for kind, unit in (("RANGEMENT", "CASIER"), ("ATTENTE", "SIEGE")):
            p = block(doc, f"{kind}-{count}")
            for i in range(count):
                p.put(unit, .6*i, 0)
    for count in (2, 3, 4, 5, 6, 8, 10, 12):
        p = block(doc, f"PAILLASSE-{count}")
        p.box(0, 0, count*.6, .75)
        for i in range(count):
            p.put("CASIER", i*.6, .06)
        p.put("LAVABO", .1, .11)


def furnish(pen, wing, use, w, depth):
    mob = pen.on(wing+"-MOBILIER")
    med = pen.on(wing+"-MEDICAL")
    water = pen.on(wing+"-SANITAIRE")
    join = pen.on(wing+"-MENUISERIE")
    if depth == CORE:
        if use == "SOINS":
            mob.put("POSTE-INFO", 2.26, .22)
            water.put("PAILLASSE-5", .4, 3.2)
        elif use == "ELEC":
            for j in range(4):
                join.put("ARMOIRE-ELEC", .45+.82*j, 3.35)
            join.put("ARMOIRE-ELEC", 3.3, .25, 90)
        elif use == "VESTIAIRE":
            join.put("RANGEMENT-5", .55, 3.35)
            join.put("RANGEMENT-3", 3.9, .4, 90)
            mob.box(.45, 1.65, 1.42, .38)
        else:
            join.put("RANGEMENT-6", .26, 3.35)
            join.put("RANGEMENT-4", 3.95, .22, 90)
            if use in ("OFFICE", "PHARMACIE"):
                water.put("PAILLASSE-3", 1.8, .18)
        return
    if use in ("CHAMBRE", "ISOLEMENT", "MATERNITE"):
        water.put("SALLE-EAU", 1.85, 0)
        join.put("RANGEMENT-3", .76, 1.6, 90)
        med.put("LIT-MEDICAL", 1.85, 5.38, -90)
        mob.put("CASIER", 3.37, 5.72)
        mob.put("SIEGE", .42, 6.14, -90)
        mob.put("POSTE-INFO", .25, 8.47, -90)
        mob.put("SIEGE", 3, 7.6)
        mob.circle(2.48, 7.87, .36)
        if use == "MATERNITE":
            med.put("LIT-MEDICAL", 2.45, 6.6, -90, .55, .55)
        # Gaine en tête de lit et prises des fluides médicaux.
        med.put("BANDEAU-4", 3.98, 3.52)
    elif use in ("BLOC OP", "IRM", "RADIO", "REVEIL"):
        water.put("PAILLASSE-6", 4.45, .2)
        join.put("RANGEMENT-8", 7.55, 1.25, 90)
        mob.put("POSTE-INFO", .25, 6.9)
        if use == "REVEIL":
            for j in range(3):
                med.put("LIT-MEDICAL", 1.2+2.25*j, 3.45)
                med.put("BANDEAU-2", 2.34+2.25*j, 5.8, 90)
                med.put("CHARIOT-2", 2.35+2.25*j, 4)
        elif use == "BLOC OP":
            med.put("LIT-MEDICAL", 3.65, 3.6)
            for x in (3, 5.35):
                med.put("SCIALYTIQUE", x, 4.65)
                med.line(x, 4.65, x, 5.85)
            med.put("ARMOIRE-ELEC", 2, 7.65)
            med.put("CHARIOT-5", 5.9, 3.3)
            med.put("CHARIOT-4", 2, 4.2)
        else:
            med.put("SCANNER", 2.6, 6.9, 0, 1, -1)
            med.put("CHARIOT-3", 5.75, 4.4)
            join.box(.18, 5.9, 2.25, .12)
    elif use in ("REUNION", "FORMATION", "SALLE FAMILLES"):
        mob.box(2.8, 3, 2.8, depth-5)
        for j in range(int(depth-5)):
            mob.put("SIEGE", 2.55, 3.2+j, 90)
            mob.put("SIEGE", 5.85, 3.74+j, -90)
        join.put("RANGEMENT-6", 4, .26)
    elif use == "ATTENTE":
        for y in (2, 4.25, 6.5):
            mob.put("ATTENTE-9", 1.65, y)
        mob.put("ATTENTE-5", 7.9, 2, 90)
    elif use == "LABORATOIRE":
        for x in (1, 3.7, 6.4):
            water.put("PAILLASSE-10", x, 2.4, 90)
            for j in range(4):
                mob.put("SIEGE", x+.8, 3+j, -90)
    else:
        mob.put("POSTE-INFO", 2, 1.75)
        mob.put("SIEGE", 2.3, 1.45, 180)
        mob.put("SIEGE", 3.28, 1.45, 180)
        if use == "BUREAU":
            mob.put("POSTE-INFO", .45, 6.1)
            join.put("RANGEMENT-5", .5, 8.14)
        else:
            water.put("PAILLASSE-3", 3.95, 6.05, 90)
            med.put("LIT-MEDICAL", .6, 6)
            med.put("BANDEAU-3", .18, 6.1)
            mob.put("SIEGE", 2.05, 6.6)


def room(pen, wing, ident, use, n, depth):
    """Un local est une composition de blocs indépendants, sélectionnables à l'import."""
    width = n*BAY
    tag = "CENTRE" if depth == CORE else "FACADE" if depth == DEPTH else "GALERIE"
    door = 90 if depth == CORE else 140 if n == 2 or use in ("CHAMBRE", "MATERNITE", "ISOLEMENT") else 110
    wall = pen.on(wing+"-CLOISONS")
    wall.put(f"REFEND-{tag}-{n}", 0, 0)
    wall.put(f"SEUIL-{n}-{door}", 0, 0)
    pen.on(wing+"-MENUISERIE").put(f"MAIN-COURANTE-{door}-{n}", 0, 0)
    pen.on(wing+"-PORTES").put(f"PORTE-{door}", .35, 0)
    if depth != CORE:
        glazing = 210 if use in ("IRM", "RADIO", "BLOC OP") else 360 if n == 2 else 300
        pen.on(wing+"-MURS").put(f"ALLEGE-{n}-{glazing}", 0, depth)
        for i in range(n):
            x = i*BAY+(BAY-glazing/100)/2
            pen.on(wing+"-VITRAGES").put(f"BAIE-{glazing}", x, depth)
            pen.on(wing+"-MENUISERIE").put(f"BSO-{glazing}", x, depth)
            pen.on(wing+"-CVC").put(f"CONVECTEUR-{glazing}", x, depth)
            pen.on(wing+"-CVC").put("POUTRE-CLIMATIQUE", i*BAY+.9, depth-.96)
    furnish(pen, wing, use, width, depth)

    # Plafond réfléchi et distributions. Chaque lot reste indépendant du mobilier.
    pen.on(wing+"-PLAFOND").put(f"PLAFOND-{tag}-{n}", 0, 0)
    for i in range(n):
        x = i*BAY+2.1
        air = pen.on(wing+"-CVC")
        air.line(x, -HALL/2, x, depth-1.6)
        size = 30 if depth == CORE else 45 if n == 1 else 60
        air.put(f"REGISTRE-{size}", x, -.55)
        for j in range(int(depth/2.1)):
            y = 1.5+2.1*j
            air.put(f"DIFFUSEUR-{size}", x, y)
            for offset in (-1.2, 1.2):
                pen.on(wing+"-ECLAIRAGE").put("DALLE-LED", x+offset, y)
        pen.on(wing+"-SSI").put("DETECTEUR", x+.65, depth/2)
        pen.on(wing+"-COURANT-FORT").line(x+1.6, -1, x+1.6, depth-.5)
        for offset in (.3, .42):
            pen.on(wing+"-FLUIDES").line(x+offset, -.8, x+offset, depth-.55)

    # Les cartouches restent horizontaux, y compris dans les ailes orientées nord-sud.
    center = 1.92 if depth == CORE else 4.2 if depth == DEPTH else 10.8
    along = width/2
    if use in ("CHAMBRE", "ISOLEMENT", "MATERNITE"):
        along = 1.1
    elif use in ("REVEIL", "BLOC OP", "RADIO", "IRM", "LABORATOIRE"):
        center = 1.55
    elif use == "ATTENTE":
        center = 3.36
    elif use == "VESTIAIRE":
        along = 2.55
    elif use in ("SOINS", "PHARMACIE", "OFFICE"):
        center = 2.17
    for lot, text, dy, size in (
        ("REPERES", ident, .36, .24), ("LOCAUX", use, 0, .25),
        ("SURFACES", f"{(width-.15)*(depth-.25):.1f} m²", -.34, .21),
    ):
        x, y = pen.at(along, center)
        Pen(pen.space, wing+"-"+lot).label(text, x, y+dy, size)
    pen.on(wing+"-REPERES").label(f"P{door}", 1, -.4, .18, pen.frame.angle)
    pen.on(wing+"-CVC").label("CTA-"+ident, width/2, depth-1.5, .21)
