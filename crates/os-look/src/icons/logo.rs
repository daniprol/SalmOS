//! The logo of SalmOS: a salmon in the shape of an S. The same drawing as `packaging/salmos.svg`, with
//! fewer details, because it is small here. The salmon that stands for the agent is another picture.

use crate::canvas::*;
use crate::skin::*;
use crate::theme::{Icons, Theme};

use super::path;

/// How large the tile is that the paths are drawn on.
const GRID: f32 = 512.;
const BODY: &str = "\
    M399 144C400 141 402 139 402 136C402 134 401 132 398 127C396 122 392 117 385 109\
    C378 100 366 86 357 78C347 70 345 65 329 60C314 54 287 45 265 46C243 47 217 53 197 66\
    C177 79 154 102 145 126C135 149 133 184 139 209C146 233 165 258 183 274\
    C200 290 227 298 245 304C263 309 279 307 291 309C302 311 308 312 315 315\
    C321 318 326 322 329 327C332 333 334 340 332 347C330 354 324 363 317 369\
    C309 375 297 380 285 382C273 384 258 383 244 381C230 379 213 376 200 370\
    C187 363 179 351 167 341C155 332 140 322 127 314C113 306 92 293 85 293C79 293 84 306 86 316\
    C88 325 96 339 100 350C103 361 108 373 106 384C105 394 97 404 91 414C86 424 76 437 73 445\
    C69 454 63 464 70 465C77 467 101 459 115 455C129 450 141 445 154 439C167 434 179 424 193 421\
    C208 419 224 421 239 422C255 423 271 428 289 427C306 426 326 424 343 416\
    C359 407 379 394 389 377C399 360 406 333 404 312C402 291 389 267 375 250\
    C362 234 338 222 322 214C306 205 289 203 280 198C270 194 267 189 264 186\
    C261 182 262 179 262 178C261 176 261 177 262 175C263 173 263 170 266 167\
    C269 163 274 158 281 154C287 151 299 148 306 147C314 145 317 146 327 146\
    C336 147 353 149 362 150C372 151 378 152 384 152C389 152 391 153 394 151\
    C397 150 398 146 399 144z";
const BELLY: &str = "\
    M392 142C386 139 370 131 357 126C345 120 330 113 316 110C302 107 287 107 274 109\
    C261 111 247 117 237 124C227 132 217 143 213 154C208 165 207 179 210 191\
    C213 202 221 214 230 223C239 231 252 237 265 242C278 248 295 248 309 254\
    C323 259 339 267 350 277C360 288 370 304 373 319C375 333 373 351 367 365\
    C361 379 349 394 336 403C322 412 304 418 288 421C272 424 254 421 240 421\
    C226 421 210 421 204 421L204 421C210 421 225 421 239 422C254 423 271 428 289 427\
    C306 426 326 424 343 416C359 407 379 394 389 377C399 360 406 333 404 312\
    C402 291 389 267 375 250C362 234 338 222 322 214C306 205 289 203 280 198\
    C270 194 267 189 264 186C261 182 262 179 262 178C261 176 261 177 262 175\
    C263 173 263 170 266 167C269 163 274 158 281 154C287 151 296 148 306 147\
    C317 146 332 147 345 148C359 149 379 151 386 152z";
const FINS: &str = "\
    M147 169C140 166 128 185 123 197C118 210 115 231 116 243C117 256 124 269 129 274\
    C134 279 140 274 146 273C152 272 158 270 165 269C173 268 193 276 193 267\
    C193 259 174 235 166 219C158 203 154 173 147 169zM385 283C390 278 406 285 415 290\
    C424 295 434 307 439 315C444 323 445 333 444 337C442 342 436 341 431 343\
    C426 345 419 347 412 349C405 352 392 365 387 360C383 355 388 331 387 318\
    C387 305 380 288 385 283z";
const EYE: (f32, f32) = (349., 101.);

pub fn logo(c: &mut Canvas, t: &Theme, x: f32, y: f32, size: f32) {
    match t.icons {
        Icons::Line => return logo_mark(c, x, y, size, t.text, WHITE),
        Icons::Contrast => return logo_mark(c, x, y, size, hex(0xffff00), BLACK),
        _ => {}
    }
    let is_pixelled = t.icons == Icons::Pixel;
    let (x, y) = (x.round(), y.round());
    let river = skin(two(hex(0x1f6f69), hex(0x0f3b39)), WHITE);
    c.skin(rect(x, y, size, size), &river.round(if is_pixelled { 0. } else { size * 0.21 }));
    let k = size / GRID;
    c.sharp(is_pixelled);
    c.path(&path(FINS), x, y, k, &hex(0xe9583f).into());
    c.path(&path(BODY), x, y, k, &hex(0xff8066).into());
    c.path(&path(BELLY), x, y, k, &hex(0xffe3da).into());
    c.sharp(false);
    eye(c, x, y, k, hex(0x0f3230));
}

/// The salmon of the logo alone, in one color. `back` shows through its eye, and a little through its
/// belly, because the S is hard to see without it. Fins would hide it too, so there are none.
pub fn logo_mark(c: &mut Canvas, x: f32, y: f32, size: f32, color: Rgba, back: Rgba) {
    // Without the tile there is room for a larger one.
    let k = size / (GRID * 0.84);
    let edge = (size - GRID * k) / 2.;
    let (x, y) = (x + edge, y + edge);
    c.path(&path(BODY), x, y, k, &color.into());
    c.path(&path(BELLY), x, y, k, &color.mix(back, 0.6).into());
    eye(c, x, y, k, back);
}

fn eye(c: &mut Canvas, x: f32, y: f32, k: f32, color: Rgba) {
    let r = 18. * k;
    let at = rect(x + EYE.0 * k - r, y + EYE.1 * k - r, r * 2., r * 2.);
    c.skin(at, &skin(color, WHITE).round(r));
}
