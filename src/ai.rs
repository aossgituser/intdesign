use crate::chief::{Design, Room};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat};
use reqwest::blocking::{
    Client, Response,
    multipart::{Form, Part},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{io::Cursor, time::Duration};

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Palette {
    pub name: String,
    pub style: String,
    pub colors: [[u8; 3]; 5],
}
pub fn encode(img: DynamicImage, fmt: ImageFormat) -> Result<String> {
    let mut data = Cursor::new(Vec::new());
    img.write_to(&mut data, fmt)?;
    Ok(STANDARD.encode(data.into_inner()))
}
pub fn decode(data: &str) -> Result<DynamicImage> {
    Ok(image::load_from_memory(&STANDARD.decode(data)?)?)
}
pub fn reference(bytes: &[u8]) -> Result<String> {
    let img = image::load_from_memory(bytes)?.thumbnail(900, 900);
    encode(DynamicImage::ImageRgb8(img.to_rgb8()), ImageFormat::Jpeg)
}
pub fn wire(room: &Room) -> Result<String> {
    encode(room.wire().into(), ImageFormat::Png)
}

pub struct Api {
    client: Client,
    key: String,
    base: String,
}
fn output(res: Response) -> Result<Value> {
    let status = res.status();
    ensure!(
        status.as_u16() != 401,
        "OpenAI rejected this API key. Check the key and project permissions."
    );
    let obj: Value = res
        .json()
        .with_context(|| format!("Unexpected API response ({status})"))?;
    ensure!(
        status.is_success(),
        "OpenAI {status}: {}",
        obj["error"]["message"].as_str().unwrap_or("Request failed")
    );
    Ok(obj)
}
impl Api {
    pub fn new(key: String) -> Result<Self> {
        ensure!(
            !key.trim().is_empty(),
            "Enter an OpenAI API key in the sidebar"
        );
        Ok(Self {
            client: Client::builder()
                .timeout(Duration::from_secs(360))
                .build()?,
            key,
            base: "https://api.openai.com/v1".into(),
        })
    }
    fn vision<T: DeserializeOwned>(&self, text: &str, images: &[String]) -> Result<T> {
        let mut content = vec![json!({"type":"text","text":text})];
        for im in images {
            let mime = if im.starts_with("/9j/") {
                "jpeg"
            } else {
                "png"
            };
            content.push(json!({"type":"image_url","image_url":{"url":format!("data:image/{mime};base64,{im}")}}));
        }
        let res=self.client.post(format!("{}/chat/completions",self.base)).bearer_auth(self.key.trim()).json(&json!({
 "model":std::env::var("ATELIER_VISION_MODEL").unwrap_or_else(|_|"gpt-4.1".into()),"response_format":{"type":"json_object"},"messages":[{"role":"user","content":content}]
 })).send()?;
        let obj = output(res)?;
        let raw = obj["choices"][0]["message"]["content"]
            .as_str()
            .context("No design returned. Check image content and model access.")?;
        serde_json::from_str(raw).context("Incomplete or malformed design response")
    }
    pub fn palettes(&self, images: &[String]) -> Result<Vec<Palette>> {
        ensure!(!images.is_empty(), "Add inspiration images first");
        #[derive(Deserialize)]
        struct Options {
            palettes: Vec<Palette>,
        }
        let mut notes = vec![];
        for batch in images.chunks(12) {
            let result:Options=self.vision("Analyse these interior inspirations. Return JSON {palettes:[{name:string,style:string,colors:[[r,g,b],...]}]}. Give three distinct coordinated schemes, exactly five RGB integer triples (0-255) each for walls, floor, upholstery, wood, accent. Describe materials, furniture silhouettes, light and styling from these photos in each style prompt.",batch)?;
            ensure!(result.palettes.len() == 3, "Expected three palettes");
            if images.len() <= 12 {
                return Ok(result.palettes);
            }
            notes.push(result.palettes);
        }
        let result:Options=self.vision(&format!("Combine all these image analyses into three distinct coherent palettes. Use JSON {{palettes:[{{name:string,style:string,colors:five RGB integer triples}}]}}. Preserve materials and styling in each style prompt. {}",serde_json::to_string(&notes)?),&[])?;
        ensure!(result.palettes.len() == 3, "Expected three palettes");
        Ok(result.palettes)
    }
    pub fn render(
        &self,
        prompt: String,
        plan: String,
        refs: &[String],
        prior: Option<&str>,
    ) -> Result<String> {
        let mut form = Form::new()
            .text("model", "gpt-image-1")
            .text("size", "1536x1024")
            .text("prompt", prompt);
        for (i, data) in prior
            .into_iter()
            .chain([plan.as_str()])
            .chain(refs.iter().take(14).map(String::as_str))
            .enumerate()
        {
            let (ext, mime) = if data.starts_with("/9j/") {
                ("jpg", "image/jpeg")
            } else {
                ("png", "image/png")
            };
            form = form.part(
                "image[]",
                Part::bytes(STANDARD.decode(data)?)
                    .file_name(format!("input{i}.{ext}"))
                    .mime_str(mime)?,
            );
        }
        let obj = output(
            self.client
                .post(format!("{}/images/edits", self.base))
                .bearer_auth(self.key.trim())
                .multipart(form)
                .send()?,
        )?;
        let data = obj["data"][0]["b64_json"]
            .as_str()
            .context("No rendered image")?;
        decode(data)?;
        Ok(data.into())
    }
    /// Vision returns dimensions and colours only. Keep source identities,
    /// material bindings and all placement decisions on the client.
    pub fn fit(&self, room: &Room, image: String, mut design: Design) -> Result<Design> {
        #[derive(Deserialize)]
        struct Fit {
            row: usize,
            size: [f64; 3],
            rgb: [u8; 3],
        }
        #[derive(Deserialize)]
        struct Response {
            fits: Vec<Fit>,
        }
        let parts=design.items.iter().enumerate().filter(|(_,p)|p.include&&p.kind().is_some_and(|k|k.studio())).map(|(i,p)|json!({"row":i,"model":p.model,"size":p.size,"at":p.at,"turn":p.turn,"rgb":p.rgb})).collect::<Vec<_>>();
        ensure!(!parts.is_empty(), "Reconstruct detailed furniture first");
        let prompt = format!(
            r#"Fit these parametric 3D meshes to the first reference image using the second image as floor plan. Room is {:.3} by {:.3} metres. Return only JSON {{"fits":[{{"row":0,"size":[0.93,0.85,2.35],"rgb":[220,200,170]}}]}}. Use existing row IDs and local depth, height, width in metres. Estimate intrinsic colour excluding lighting. Preserve uncertain values, limit each dimension adjustment to 25 percent. Objects use X right, Z down and counterclockwise degrees. {}"#,
            room.width,
            room.depth,
            serde_json::to_string(&parts)?
        );
        let result: Response = self.vision(&prompt, &[image, wire(room)?])?;
        let mut seen = std::collections::HashSet::new();
        ensure!(!result.fits.is_empty(), "No visible details matched");
        for fit in result.fits {
            let p = design.items.get_mut(fit.row).context("Unknown fit row")?;
            ensure!(
                seen.insert(fit.row) && p.include && p.kind().is_some_and(|k| k.studio()),
                "Unexpected fit row"
            );
            p.rgb = fit.rgb;
            if !design.replacements.contains_key(&fit.row) {
                for (v, new) in p.size.iter_mut().zip(fit.size) {
                    ensure!(
                        (0.75..=1.25).contains(&(new / *v)),
                        "Requested dimension exceeds fit limits"
                    );
                    *v = new;
                }
            }
        }
        Ok(design)
    }
    pub fn extract(&self, room: &Room, render: String) -> Result<Design> {
        let labels: Vec<_> = atelier::library::Furniture::ALL
            .into_iter()
            .filter(|k| !k.is_detail() && !k.studio())
            .map(|k| k.label())
            .collect();
        let request = format!(
            r#"Analyse the first image against the second (floor plan). Return JSON {{"items":[{{"name":"detailed item and material","model":"exact library label","rgb":[165,125,80],"at":[0,0],"lift":0,"turn":0,"size":[0.8,0.9,2.1],"include":true}}],"finishes":["location, material, colour, application"],"materials":[{{"surface":"upholstery","rgb":[217,200,174],"keywords":["linen","chenille"]}}]}}. For each visible surface use one materials entry per category. Valid categories are floor, ceiling, upholstery, sofa_legs, coffee_table, mantel, picture_frame. Give target RGB and short material name fragments including close alternatives (e.g. oak, walnut, bone, brass). Omit other categories from materials. Describe visible wall paint, curtains, cushions, books, bowls and vases in English in finishes only. Omit absent details. The app places these from geometry. Catalogue other furnishings individually. Library labels: {labels:?}. Map each to closest suitable model or use model "" and include false for unsupported items. Include every surface finish, fixture and built-in in finishes. Use RGB integers. Estimate size [depth,height,width] metres. Room {:.2} m wide x {:.2} m deep. at = bottom centre [x,z] metres from room centre, +x right, +z down the plan. lift metres above floor, turn degrees CCW from facing right. Keep pieces inside, avoid overlaps and openings (orange doors, blue windows)."#,
            room.width, room.depth
        );
        let mut d: Design = self.vision(&request, &[render, wire(room)?])?;
        d.replacements.clear();
        ensure!(
            !d.items.is_empty() || !d.finishes.is_empty() || !d.materials.is_empty(),
            "No design details found"
        );
        Ok(d)
    }
}
pub fn prompt(room: &Room, p: &Palette, brief: &str, revision: bool) -> String {
    let order = if revision {
        "Edit the first photo preserving camera and unchanged features. The second image is the floor plan."
    } else {
        "The first image is the floor plan."
    };
    format!(
        "{order} Subsequent images are style references only. Create one photorealistic interior photograph at eye level, no diagram, labels or collage. Room: {} ({:.2} × {:.2} m). Respect architecture, wall locations, windows (blue) and doors (orange). Style: {}. RGB palette for walls, floor, upholstery, wood and accent: {:?}. Designer instructions: {brief}",
        room.name, room.width, room.depth, p.style, p.colors
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
    };
    #[test]
    fn local_vision_edit_revision_and_extraction() -> Result<()> {
        let server = TcpListener::bind("127.0.0.1:0")?;
        let mut api = Api::new("test-key".into())?;
        api.base = format!("http://{}", server.local_addr()?);
        api.client = Client::builder()
            .timeout(Duration::from_secs(10))
            .no_proxy()
            .build()?;
        let room = Room::demo();
        let img = wire(&room)?;
        let reference = reference(&STANDARD.decode(&img)?)?;
        let photo = json!({"data":[{"b64_json":img}]});
        let chat = |v: Value| json!({"choices":[{"message":{"content":v.to_string()}}]});
        let options = chat(json!({"palettes":crate::ui::samples()}));
        let details = chat(
            json!({"items":[crate::chief::Piece::new(atelier::library::Furniture::Chair)],"finishes":["Ash floor"]}),
        );
        let worker = std::thread::spawn(move || {
            for (i, reply) in [
                options,
                photo.clone(),
                photo,
                details,
                chat(json!({"fits":[{"row":0,"size":[0.94,0.85,2.36],"rgb":[211,202,197]}]})),
            ]
            .iter()
            .enumerate()
            {
                let (mut stream, _) = server.accept().unwrap();
                let mut reader = BufReader::new(&stream);
                let mut header = String::new();
                while !header.ends_with("\r\n\r\n") {
                    assert_ne!(reader.read_line(&mut header).unwrap(), 0)
                }
                let head = header.to_lowercase();
                assert!(head.contains("authorization: bearer test-key"));
                let len = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                let mut bytes = vec![0; len];
                reader.read_exact(&mut bytes).unwrap();
                if i == 1 || i == 2 {
                    assert!(head.contains("/images/edits"));
                    let text = String::from_utf8_lossy(&bytes);
                    assert_eq!(text.matches("name=\"image[]\"").count(), i + 1);
                    assert!(text.contains("linen"));
                } else {
                    assert!(head.contains("/chat/completions"));
                    let req: Value = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(
                        req["messages"][0]["content"].as_array().unwrap().len(),
                        if i == 0 { 2 } else { 3 }
                    );
                }
                let body = reply.to_string();
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        let refs = vec![reference];
        let options = api.palettes(&refs)?;
        let original = api.render(
            prompt(&room, &options[0], "linen", false),
            img.clone(),
            &refs,
            None,
        )?;
        let edited = api.render(
            prompt(&room, &options[0], "linen rug", true),
            img,
            &refs,
            Some(&original),
        )?;
        let details = api.extract(&room, edited.clone())?;
        assert_eq!(details.items.len(), 1);
        assert_eq!(details.finishes, ["Ash floor"]);
        let fit = api.fit(
            &room,
            edited,
            Design {
                items: vec![crate::chief::Piece::new(
                    atelier::library::Furniture::Lounge,
                )],
                ..Default::default()
            },
        )?;
        assert_eq!(fit.items[0].rgb, [211, 202, 197]);
        worker.join().unwrap();
        Ok(())
    }
}
