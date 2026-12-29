from processing_py import *                                                                                                                    
                                                                                                                                         

class Model:
    def __init__(self):
        self.angle = 0.0
        self.mode = 0
        self.dir_light = create_directional_light((1.0, 0.98, 0.95), 0.5)
        self.dir_light.position(300.0, -400.0, 300.0)
        self.dir_light.look_at(0.0, 0.0, 0.0)


def setup():
    size(800, 600)
    mode_3d()
    orbit_camera()                                                                                                                       

    return Model()

def draw(m):
    if key_just_pressed(KEY_1):
        mode_3d()                                                                                                                        
        orbit_camera()
        m.mode = 0
    if key_just_pressed(KEY_2):                                                                                                          
        mode_3d()
        free_camera()                                                                                                                    
        m.mode = 1
    if key_just_pressed(KEY_3):
        mode_2d()                                                                                                                        
        pan_camera()
        m.mode = 2                                                                                                                         
                
    background(13, 13, 18)
    light(m.dir_light)
    if m.mode < 2:
        fill(255, 217, 145)
        roughness(0.3)                                                                                                                   
        metallic(0.8)
        push_matrix()                                                                                                                    
        rotate(-m.angle)
        box(100.0, 100.0, 100.0)
        pop_matrix()                                                                                                                     
    else:
        fill(204, 77, 51)                                                                                                                
        rect(300.0, 200.0, 200.0, 200.0)                                                                                                 

    m.angle += 0.02                                                                                                                        
                
run()
