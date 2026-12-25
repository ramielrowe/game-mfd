//! Puts the picture of an MFD on its screen.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::camera::RenderTarget;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::WindowRef;

use crate::canvas::{Picture, Rgb, SIZE, paint};

/// Where the square that an MFD shows begins on its 768 x 1024 screen.
const TOP: f32 = 256.0;
const BLACK: Rgb = Rgb(0, 0, 0);

/// What the window of an MFD shows. It begins black.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Canvas(pub Picture);

impl Default for Canvas {
    fn default() -> Self {
        Self(Picture::new(BLACK))
    }
}

/// The image that carries the picture of a window, once it has its camera.
#[derive(Component, Debug)]
pub struct Shown(Handle<Image>);

/// Paints the pictures that have changed and shows them. A window that is new gets a
/// camera, and the image in front of it.
pub fn show_pictures(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    windows: Query<(Entity, Ref<Canvas>, Option<&Shown>)>,
) {
    for (window, canvas, shown) in &windows {
        match shown {
            Some(Shown(image)) => {
                if canvas.is_changed() {
                    images.insert(image, pixels(&canvas.0));
                }
            }
            None => {
                let image = images.add(pixels(&canvas.0));
                // The part of the screen above the square stays black.
                let camera = Camera {
                    target: RenderTarget::Window(WindowRef::Entity(window)),
                    clear_color: ClearColorConfig::Custom(Color::BLACK),
                    ..default()
                };
                let camera = commands.spawn((Camera2d, camera)).id();
                commands.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(TOP),
                        width: Val::Px(SIZE),
                        height: Val::Px(SIZE),
                        ..default()
                    },
                    ImageNode::new(image.clone()),
                    UiTargetCamera(camera),
                ));
                commands.entity(window).insert(Shown(image));
            }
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
    use super::*;

    fn picture(grey: u8) -> Canvas {
        Canvas(Picture::new(Rgb(grey, grey, grey)))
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

    fn set(app: &mut App, window: Entity, canvas: Canvas) {
        app.world_mut().get_mut::<Canvas>(window).unwrap().set_if_neq(canvas);
        app.update();
    }

    /// The cameras of a window.
    fn cameras(app: &mut App, window: Entity) -> Vec<(Entity, ClearColorConfig)> {
        let mut cameras = app.world_mut().query::<(Entity, &Camera)>();
        let of_window = cameras.iter(app.world()).filter(|(_, camera)| {
            matches!(camera.target, RenderTarget::Window(WindowRef::Entity(it)) if it == window)
        });
        of_window.map(|(entity, camera)| (entity, camera.clear_color)).collect()
    }

    /// The nodes in front of the camera of a window.
    fn nodes(app: &mut App, window: Entity) -> Vec<(Node, Handle<Image>)> {
        let [(camera, _)] = cameras(app, window)[..] else { panic!("not one camera") };
        let mut nodes = app.world_mut().query::<(&Node, &ImageNode, &UiTargetCamera)>();
        let of_camera = nodes.iter(app.world()).filter(|(.., target)| target.0 == camera);
        of_camera.map(|(node, image, _)| (node.clone(), image.image.clone())).collect()
    }

    /// What a window shows: the first pixel of its only image.
    fn shown(app: &mut App, window: Entity) -> u8 {
        let [(_, image)] = &nodes(app, window)[..] else { panic!("not one image") };
        let image = app.world().resource::<Assets<Image>>().get(image).unwrap();
        image.data.as_ref().unwrap()[0]
    }

    fn painted(app: &App) -> usize {
        app.world().resource::<Painted>().0
    }

    #[test]
    fn each_mfd_shows_its_own_picture() {
        let mut app = app();
        let (one, two) = (window(&mut app), window(&mut app));
        set(&mut app, one, picture(10));
        set(&mut app, two, picture(20));
        assert_eq!([one, two].map(|window| shown(&mut app, window)), [10, 20]);
        set(&mut app, one, picture(11));
        assert_eq!([one, two].map(|window| shown(&mut app, window)), [11, 20]);
    }

    /// In the square that can be seen, in the right colours, and without the picture
    /// before it. The rest of the screen is black.
    #[test]
    fn a_picture_is_shown_as_it_was_painted() {
        let mut app = app();
        let window = window(&mut app);
        set(&mut app, window, picture(10));
        let [(node, image)] = &nodes(&mut app, window)[..] else { panic!("not one image") };
        let place = (node.position_type, node.left, node.top, node.width, node.height);
        let square = (Val::Px(0.0), Val::Px(256.0), Val::Px(768.0), Val::Px(768.0));
        assert_eq!(place, (PositionType::Absolute, square.0, square.1, square.2, square.3));
        let image = app.world().resource::<Assets<Image>>().get(image).unwrap();
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb);
        assert!(image.asset_usage.contains(RenderAssetUsages::MAIN_WORLD));
        let [(_, clear)] = cameras(&mut app, window)[..] else { panic!("not one camera") };
        assert!(matches!(clear, ClearColorConfig::Custom(Color::BLACK)), "{clear:?}");
    }

    #[test]
    fn an_equal_picture_is_not_painted_again() {
        let mut app = app();
        let window = window(&mut app);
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

    /// Later windows get theirs too, and none a second one.
    #[test]
    fn each_window_gets_one_camera() {
        let mut app = app();
        let one = window(&mut app);
        app.update();
        let two = window(&mut app);
        for _ in 0..3 {
            app.update();
            assert_eq!([one, two].map(|window| cameras(&mut app, window).len()), [1, 1]);
            assert_eq!([one, two].map(|window| shown(&mut app, window)), [0, 0]);
        }
    }
}
