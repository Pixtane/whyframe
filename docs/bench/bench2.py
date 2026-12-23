from manim import *
class B(Scene):
    def construct(self):
        P=NumberPlane(x_range=[-14,14,1],y_range=[-8,8,1])
        sq=Polygon([0,0,0],[1,0,0],[1,1,0],[0,1,0],color=YELLOW,fill_opacity=.4)
        i=Arrow([0,0,0],[1,0,0],buff=0,color=GREEN); j=Arrow([0,0,0],[0,1,0],buff=0,color=RED)
        caps=["A matrix is a motion of the whole grid","Watch the unit square","Straight lines stay straight","And back again"]
        old=None
        g=VGroup(P,sq,i,j)
        for k,(c,m) in enumerate(zip(caps,[None,[[1,1],[0.3,1]],[[1.3,-.5],[0.2,1]],[[1,0],[0,1]]])):
            t=Text(c,font_size=32).to_edge(DOWN)
            self.play(FadeIn(t),*([FadeOut(old)] if old else []),run_time=.3); old=t; self.wait(2.7)
            if k==0: self.play(Create(P),run_time=1.5); self.play(FadeIn(sq),GrowArrow(i),GrowArrow(j),run_time=1)
            else: self.play(ApplyMatrix(m,g),run_time=4)
            self.wait(1)
