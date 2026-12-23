from manim import *
import numpy as np, math
class B(Scene):
    def construct(self):
        ax=Axes(x_range=[-7,7,1],y_range=[-2.4,2.4,1],x_length=12,y_length=5.5,axis_config={"include_numbers":False})
        f=ax.plot(np.cos,color=BLUE)
        m=ValueTracker(1)
        def T(x):
            n=m.get_value(); s=0;k=0
            while k<n+1-1e-9:
                w=min(1,n-k+1); s+=w*(-1)**k*x**(2*k)/math.factorial(2*k); k+=1
            return max(-2.4,min(2.4,s))
        t=always_redraw(lambda: ax.plot(T,color=ORANGE))
        cap=Text("Every new term moves the point where the curves part",font_size=28).to_edge(DOWN)
        self.play(FadeIn(cap)); self.wait(3)
        self.play(Create(ax),run_time=1); self.play(Create(f),run_time=1.6); self.add(t)
        self.play(m.animate.set_value(5),run_time=5); self.play(m.animate.set_value(8),run_time=5); self.wait(3)
