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

"""Primitives de dessin en mètres et changement de repère des travées."""

from dataclasses import dataclass
from math import cos, radians, sin

from ezdxf.enums import TextEntityAlignment


@dataclass(frozen=True)
class Frame:
    """L'axe local X longe le couloir, Y va du seuil vers le fond du local.

    Les réflexions s'appliquent aux blocs mais jamais aux inscriptions, placées
    directement dans l'espace objet pour rester lisibles de chaque côté.
    """

    x: float
    y: float
    angle: int = 0
    sx: int = 1
    sy: int = 1

    def point(self, x, y):
        c, s = round(cos(radians(self.angle))), round(sin(radians(self.angle)))
        return self.x + c*x*self.sx - s*y*self.sy, self.y + s*x*self.sx + c*y*self.sy


class Pen:
    """Même vocabulaire pour définir un symbole ou le poser sur le plan."""

    def __init__(self, space, layer="0", frame=Frame(0, 0)):
        self.space, self.layer, self.frame = space, layer, frame
        self.at = frame.point

    def on(self, layer):
        return Pen(self.space, layer, self.frame)

    def line(self, x, y, u, v):
        self.space.add_line(self.at(x, y), self.at(u, v), dxfattribs={"layer": self.layer})

    def path(self, points, closed=False):
        self.space.add_lwpolyline([self.at(*p) for p in points], close=closed,
                                  dxfattribs={"layer": self.layer})

    def box(self, x, y, w, h, solid=False):
        corners = [(x, y), (x+w, y), (x+w, y+h), (x, y+h)]
        if solid:
            hatch = self.space.add_hatch(color=256, dxfattribs={"layer": self.layer})
            hatch.paths.add_polyline_path([self.at(*p) for p in corners], is_closed=True)
        else:
            self.path(corners, True)

    def circle(self, x, y, r):
        self.space.add_circle(self.at(x, y), r, dxfattribs={"layer": self.layer})

    def arc(self, x, y, r, start, end):
        # Les arcs sont définis dans les blocs avant toute symétrie.
        assert self.frame == Frame(0, 0)
        self.space.add_arc((x, y), r, start, end, dxfattribs={"layer": self.layer})

    def put(self, name, x, y, angle=0, sx=1, sy=1):
        # Une réflexion inverse le sens de rotation du repère enfant.
        f = self.frame
        self.space.add_blockref(name, self.at(x, y), dxfattribs={
            "layer": self.layer, "rotation": f.angle + f.sx*f.sy*angle,
            "xscale": sx*f.sx, "yscale": sy*f.sy,
        })

    def label(self, value, x, y, size=.25, angle=0):
        self.space.add_text(value, height=size, rotation=angle,
                            dxfattribs={"layer": self.layer}).set_placement(
            self.at(x, y), align=TextEntityAlignment.MIDDLE_CENTER)

    def dimension(self, start, end, y):
        """Chaîne de cote décomposée, lisible sans moteur de cotation CAO."""
        self.line(start, y, end, y)
        for x in (start, end):
            self.line(x, y-.5, x, y+.5)
            self.line(x-.18, y-.18, x+.18, y+.18)
        self.label(f"{end-start:.2f}", (start+end)/2, y+.42, .32, self.frame.angle)


def layer(doc, name, color, hidden=False):
    item = doc.layers.add(name, color=color)
    if hidden:
        item.off()


def block(doc, name):
    return Pen(doc.blocks.new(name))
