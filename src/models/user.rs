use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub login: String,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    /// The hash WordPress stored, until the user first logs in here.
    #[serde(skip)]
    pub legacy_password: Option<String>,
    pub role: String,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            login: fake.unique().user_name(),
            name: fake.name(),
            email: fake.unique().email(),
            password: "password",
            role: "editor",
        })
    }
}
