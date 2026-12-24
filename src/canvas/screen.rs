//! Puts the picture of an MFD on its screen.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::camera::RenderTarget;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::WindowRef;

use super::{Picture, SIZE, paint};

/// Where the square that an MFD shows begins on its 768 x 1024 screen.
const TOP: f32 = 256.0;

/// What the window of an MFD shows in front of Classic's pages. Nothing, in Classic.
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct Canvas(pub Option<Picture>);

/// The node that carries the picture of a window, once there has been one.
#[derive(Component, Debug)]
pub struct Shown {
    node: Entity,
    image: Handle<Image>,
}

/// Paints the pictures that have changed and shows them.
pub fn show_pictures(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    windows: Query<(Entity, Ref<Canvas>, Option<&Shown>)>,
    cameras: Query<(Entity, &Camera)>,
    mut nodes: Query<&mut Visibility>,
) {
    for (window, canvas, shown) in &windows {
        match (&canvas.0, shown) {
            (picture, Some(shown)) if canvas.is_changed() => {
                if let Some(picture) = picture {
                    images.insert(&shown.image, pixels(picture));
                }
                if let Ok(mut visibility) = nodes.get_mut(shown.node) {
                    visibility.set_if_neq(match picture {
                        Some(_) => Visibility::Inherited,
                        None => Visibility::Hidden,
                    });
                }
            }
            (Some(picture), None) => {
                let of_window = |camera: &Camera| match camera.target {
                    RenderTarget::Window(WindowRef::Entity(target)) => target == window,
                    _ => false,
                };
                let Some((camera, _)) = cameras.iter().find(|(_, c)| of_window(c)) else {
                    continue;
                };
                let image = images.add(pixels(picture));
                let node = commands.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(TOP),
                        width: Val::Px(SIZE),
                        height: Val::Px(SIZE),
                        ..default()
                    },
                    ImageNode::new(image.clone()),
                    GlobalZIndex(1),
                    UiTargetCamera(camera),
                ));
                let node = node.id();
                commands.entity(window).insert(Shown { node, image });
            }
            _ => {}
        }
    }
}

/// The picture as Bevy takes it. It keeps a copy beside the one on the graphics card.
/// Without that, a new picture counts as one that wasn't there before and not as a
/// change, and the screen goes on showing the last one for another frame.
fn pixels(picture: &Picture) -> Image {
    let pixels = paint(picture, 1.0);
    let size =
        Extent3d { width: pixels.width(), height: pixels.height(), depth_or_array_layers: 1 };
    Image::new(
        size,
        TextureDimension::D2,
        pixels.take(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::super::Rgb;
    use super::*;

    fn picture(grey: u8) -> Canvas {
        Canvas(Some(Picture::new(Rgb(grey, grey, grey))))
    }

    #[derive(Resource, Default)]
    struct Painted(usize);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<Painted>()
            .add_systems(Update, show_pictures)
            .add_systems(
                Last,
                |mut events: EventReader<AssetEvent<Image>>, mut painted: ResMut<Painted>| {
                    let new = |e: &&AssetEvent<Image>| {
                        matches!(e, AssetEvent::Added { .. } | AssetEvent::Modified { .. })
                    };
                    painted.0 += events.read().filter(new).count();
                },
            );
        app
    }

    fn window(app: &mut App) -> Entity {
        app.world_mut().spawn(Canvas::default()).id()
    }

    fn camera(app: &mut App, window: Entity) -> Entity {
        let target = RenderTarget::Window(WindowRef::Entity(window));
        app.world_mut().spawn(Camera { target, ..default() }).id()
    }

    fn set(app: &mut App, window: Entity, canvas: Canvas) {
        app.world_mut().get_mut::<Canvas>(window).unwrap().set_if_neq(canvas);
        app.update();
    }

    /// What a window shows: the camera, the first pixel, and whether it can be seen.
    fn shown(app: &App, window: Entity) -> Option<(Entity, u8, bool)> {
        let shown = app.world().get::<Shown>(window)?;
        let image = app.world().resource::<Assets<Image>>().get(&shown.image).unwrap();
        let visible = app.world().get::<Visibility>(shown.node).unwrap() != Visibility::Hidden;
        let camera = app.world().get::<UiTargetCamera>(shown.node).unwrap().0;
        Some((camera, image.data.as_ref().unwrap()[0], visible))
    }

    fn painted(app: &App) -> usize {
        app.world().resource::<Painted>().0
    }

    #[test]
    fn each_mfd_shows_its_own_picture() {
        let mut app = app();
        let (one, two) = (window(&mut app), window(&mut app));
        let (camera_two, camera_one) = (camera(&mut app, two), camera(&mut app, one));
        set(&mut app, one, picture(10));
        set(&mut app, two, picture(20));
        assert_eq!(shown(&app, one), Some((camera_one, 10, true)));
        assert_eq!(shown(&app, two), Some((camera_two, 20, true)));
        set(&mut app, one, picture(11));
        assert_eq!(shown(&app, one), Some((camera_one, 11, true)));
        assert_eq!(shown(&app, two), Some((camera_two, 20, true)));
        let nodes = app.world_mut().query::<&ImageNode>().iter(app.world()).count();
        assert_eq!(nodes, 2);
    }

    /// In the square that can be seen, in front of Classic, in the right colours, and
    /// without the picture before it.
    #[test]
    fn a_picture_is_shown_as_it_was_painted() {
        let mut app = app();
        let window = window(&mut app);
        camera(&mut app, window);
        set(&mut app, window, picture(10));
        let shown = app.world().get::<Shown>(window).unwrap();
        let node = app.world().get::<Node>(shown.node).unwrap();
        let place = (node.position_type, node.left, node.top, node.width, node.height);
        let square = (Val::Px(0.0), Val::Px(256.0), Val::Px(768.0), Val::Px(768.0));
        assert_eq!(place, (PositionType::Absolute, square.0, square.1, square.2, square.3));
        assert!(app.world().get::<GlobalZIndex>(shown.node).unwrap().0 > 0);
        let image = app.world().resource::<Assets<Image>>().get(&shown.image).unwrap();
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
        assert!(image.asset_usage.contains(RenderAssetUsages::MAIN_WORLD));
    }

    #[test]
    fn an_equal_picture_is_not_painted_again() {
        let mut app = app();
        let window = window(&mut app);
        camera(&mut app, window);
        set(&mut app, window, picture(10));
        app.update();
        assert_eq!(painted(&app), 1);
        set(&mut app, window, picture(10));
        app.update();
        assert_eq!(painted(&app), 1);
        set(&mut app, window, picture(11));
        app.update();
        assert_eq!(painted(&app), 2);
    }

    #[test]
    fn classic_has_no_picture_in_front_of_it() {
        let mut app = app();
        let window = window(&mut app);
        let camera = camera(&mut app, window);
        app.update();
        assert_eq!(shown(&app, window), None);
        set(&mut app, window, picture(10));
        set(&mut app, window, Canvas(None));
        assert_eq!(shown(&app, window).map(|s| s.2), Some(false));
        // The same one as before comes back too.
        set(&mut app, window, picture(10));
        assert_eq!(shown(&app, window), Some((camera, 10, true)));
    }

    #[test]
    fn a_picture_waits_for_its_camera() {
        let mut app = app();
        let window = window(&mut app);
        set(&mut app, window, picture(10));
        app.update();
        assert_eq!(shown(&app, window), None);
        let camera = camera(&mut app, window);
        app.update();
        assert_eq!(shown(&app, window), Some((camera, 10, true)));
    }
}
