// Capture GPUI primitives and atlas pixels in the disposable test backend.
thread_local! { pub(crate) static QA_TILES: std::cell::RefCell<HashMap<u32,Vec<u8>>> = Default::default(); }

pub(crate) fn qa_dump(scene: &crate::Scene, size: Size<Pixels>, scale: f32, name: &str) {
    use crate::{
        Corners, Rgba, ScaledPixels as S,
        scene::{PaintOperation, Primitive},
    };
    use std::fmt::Write;
    let (w, h) = (
        (f32::from(size.width) * scale).round() as u32,
        (f32::from(size.height) * scale).round() as u32,
    );
    let mut img = image::RgbImage::new(w, h);
    let mut log = String::new();
    QA_TILES.with(|tiles|{
        let tiles=tiles.borrow();
        for op in &scene.paint_operations {
            let PaintOperation::Primitive(p)=op else {continue};
            let b=p.bounds();
            let clip=b.intersect(&p.content_mask().bounds);
            let (ox,oy,bw,bh)=(b.origin.x.0,b.origin.y.0,b.size.width.0,b.size.height.0);
            let (left,top,width,height)=(clip.origin.x.0,clip.origin.y.0,clip.size.width.0,clip.size.height.0);
            let (x1,y1,x2,y2)=(left.round()as u32,top.round()as u32,((left+width).round()as u32).min(w),((top+height).round()as u32).min(h));
            let rect=|r:Corners<S>,sample:&mut dyn FnMut(f32,f32,f32)->Rgba|{
                for y in y1..y2 {
                    for x in x1..x2 {
                        let dx=x as f32+0.5-ox;
                        let dy=y as f32+0.5-oy;
                        let radius=match(dx<bw/2.,dy<bh/2.){(true,true)=>r.top_left,(true,false)=>r.bottom_left,(false,true)=>r.top_right,(false,false)=>r.bottom_right}.0.min(bw/2.).min(bh/2.);
                        let dist=(radius-dx.min(bw-dx)).max(0.).hypot((radius-dy.min(bh-dy)).max(0.));
                        if dist>radius+0.5{continue}
                        let mut color=sample(dx,dy,radius-dist);
                        color.a*=if radius>0.{(radius+0.5-dist).clamp(0.,1.)}else{1.};
                        if color.a<=0.{continue}
                        let target=img.get_pixel_mut(x,y);
                        for (channel,src) in target.0.iter_mut().zip([color.r,color.g,color.b]){
                            *channel=(src*255.*color.a+(1.-color.a)*(*channel as f32)).round() as u8;
                        }
                    }
                }
            };
            let mut rect=rect;
            match p{
                Primitive::Quad(q)=>{
                    let color:Rgba=q.background.solid.into();let border:Rgba=q.border_color.into();let edges=q.border_widths;
                    writeln!(&mut log,"quad {ox} {oy} {bw} {bh} {color:?} clip {left} {top} {width} {height}").unwrap();
                    if color.a==0. && border.a==0.{continue}
                    rect(q.corner_radii,&mut |x,y,curve|{
                        if (x<edges.left.0||y<edges.top.0||bw-x<edges.right.0||bh-y<edges.bottom.0||(q.corner_radii.top_left.0>0. && curve<edges.left.0))&&border.a>0.{border}else{color}
                    });
                },
                Primitive::MonochromeSprite(_) | Primitive::PolychromeSprite(_)=>{
                    let (tile,mono,radius,opacity)=match p{
                        Primitive::MonochromeSprite(s)=>(&s.tile,Some(Rgba::from(s.color)),Corners::default(),1.),
                        Primitive::PolychromeSprite(s)=>(&s.tile,None,s.corner_radii,s.opacity),_=>unreachable!()};
                    let Some(buf)=tiles.get(&tile.tile_id.0) else{continue};
                    let sw=tile.bounds.size.width.0 as usize;let sh=tile.bounds.size.height.0 as usize;
                    let channels=buf.len()/(sw*sh);
                    if mono.is_none() || (sw as f32 >= 2. * bw - 1. && sh as f32 >= 2. * bh - 1.) {
                        writeln!(&mut log,"image {ox} {oy} {bw} {bh} src {sw} {sh} radius {} clip {left} {top} {width} {height}", radius.top_left.0).unwrap();
                    }
                    rect(radius,&mut|x,y,_|{
                        let sx=((x/bw*sw as f32)as usize).min(sw-1);
                        let sy=((y/bh*sh as f32)as usize).min(sh-1);
                        let p=(sy*sw+sx)*channels;
                        if let Some(mut color)=mono{
                            color.a*=buf[p+channels-1]as f32/255.;
                            color
                        } else{
                            Rgba{b:buf[p]as f32/255.,g:buf[p+1]as f32/255.,r:buf[p+2]as f32/255.,a:opacity*buf[p+3]as f32/255.}
                        }
                    });
                },
                _=>{}
            }
        }
    });
    std::fs::write(format!("{name}.txt"), log).unwrap();
    img.save(format!("{name}.png")).unwrap();
}
