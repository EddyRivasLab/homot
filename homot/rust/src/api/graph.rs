use flutter_rust_bridge::frb;
use serde::{Serialize, Deserialize};
use fjall::{Config, PartitionCreateOptions,UserValue, Slice, PartitionHandle};
use std::sync::atomic::AtomicI64;
use std::{collections::HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek};
use dashmap::DashMap;
use std::cmp::Reverse;
use rayon::prelude::*;
use std::sync::{Arc, Mutex};
use std::f64::MAX;

const UNKNOWN_TAXID:i64 = -1;

// Domain ID of the placeholder domain given to sequences missing from the annotation
// database (see placeholder_sequence).  Never a real domain's ID.
const PLACEHOLDER_DOMAIN_ID: u32 = 0xffffffff;
const PLACEHOLDER_CLAN_ID: u32 = 0xffffffff;
#[derive(Clone, Serialize, Deserialize)]
pub struct Dmap{
    pub domain: u32,
    pub name: String,
    pub description: String,
    pub clan_name: String,
    pub hmm_length: u32,
    pub source: AnnotationType, // what type of annotation is this from?
    // fields below here are only used for Interpro annotations
    pub ip_short: String,
    pub ip_long: String,
    pub pfam_name: String,
    pub i_type: IEntryType,
}

impl From<&Dmap> for Slice{
    fn from(val: &Dmap) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for Dmap").into()
    }
}

impl From<&UserValue> for Dmap{
    fn from(value: &UserValue) -> Self{
        let item: Dmap = rmp_serde::from_slice(value).expect("Deserialization error for Dmap");
        item
    }
}

// Enum that holds the source of the annotation data
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub enum AnnotationType{Hmmer, Interpro, Other}

impl From<&AnnotationType> for Slice{
    fn from(val: &AnnotationType) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for AnnotationType").into()
    }
}

impl From<&UserValue> for AnnotationType{
    fn from(value: &UserValue) -> Self{
        let item: AnnotationType = rmp_serde::from_slice(value).expect("Deserialization error for AnnotationType");
        item
    }
}

// Enum that holds the type of entry for an Interpro Annotation
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub enum IEntryType{Superfamily, Family, Domain, Repeat, Site, Other}

impl From<&IEntryType> for Slice{
    fn from(val: &IEntryType) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for IEntryType").into()
    }
}

impl From<&UserValue> for IEntryType{
    fn from(value: &UserValue) -> Self{
        let item: IEntryType = rmp_serde::from_slice(value).expect("Deserialization error for IEntryType");
        item
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[frb(non_final)]
pub struct Node{
    pub taxid: i64,
    pub parent: i64,
    #[frb(non_final)]
    pub children: Vec<i64>,
    pub rank: String,
    pub ranknum: u32,
    pub name: String,
    #[frb(non_final)]
    pub hits_below: i64,
    pub hits: Vec<i64>,
    #[frb(non_final)]
    pub my_arc_start: f64, // Not used on the Rust side, but useful for Flutter visualization
    #[frb(non_final)]
    pub my_arc_end: f64,    // Not used on the Rust side, but useful for Flutter visualization
 //   #[frb(non_final)]
 //   pub scale_factor: f64,  // used on Dart side in cases where we need to adjust a taxon's 
}
impl From<&Node> for Slice{
    fn from(val: &Node) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for Node").into()
    }
}

impl From<&UserValue> for Node{
    fn from(value: &UserValue) -> Self{
        let item: Node = rmp_serde::from_slice(value).expect("Deserialization error for Node");
        item
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Domain{
    pub name: String,
    pub clan: String,
    pub description: String,
    pub hmm_length: u32,  // Length of the HMM for this domain
    pub seq_start: u32,
    pub seq_end: u32,
    pub hmm_start: u32,
    pub hmm_end: u32,
    pub dom_evalue: f64,
    pub full_match_start: bool,
    pub full_match_end: bool,
    pub from_blast: bool, // was this domain hit from a blast search?
    pub source: AnnotationType, // what type of annotation is this from?
    // fields below here are only used for Interpro annotations
    pub ip_short: String,
    pub ip_long: String,
    pub pfam_name: String,
    pub i_type: IEntryType,
  }
impl From<&Domain> for Slice{
    fn from(val: &Domain) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for Domain").into()
    }
}

impl From<&UserValue> for Domain{
    fn from(value: &UserValue) -> Self{
        let item: Domain = rmp_serde::from_slice(value).expect("Deserialization error for Domain");
        item
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Hit{
    pub name: String,  // Name of the sequence that the hit was to
    pub sequence: String,  // Sequence  that was hit
    pub description: String, // Description of the sequence that was hit
    pub taxid: i64, // taxid of the sequence we hit
    pub seq_length: u32,  // length of sequence. need this to handle hits without annotation dato
    pub seq_evalue: f64,
    pub structure_domains: Vec<Domain>,  // The (possibly-shortened) domains that make up the 
    // sequence's domain structure
    pub domains: Vec<Domain>,  // all of the domains that hit this sequence
    pub queries: Vec<Domain>,  // Queries that were hit
  }

impl From<&Hit> for Slice{
    fn from(val: &Hit) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for Hit").into()
    }
}

impl From<&UserValue> for Hit{
    fn from(value: &UserValue) -> Self{
        let item: Hit = rmp_serde::from_slice(value).expect("Deserialization error for Hit");
        item
    }
}

// enum for different types of input files
#[derive(PartialEq, Eq)]
pub enum DataFileType{
    DomTblOut,
    Blast,
    Infer
}



// structure that only exists for returning results

#[derive(Serialize, Deserialize, Clone)]
pub struct HitResults{
    pub categories: Vec<SigCategory>,
    pub hits: Vec<i64>,  // Must be sorted in ascending order by e-value so that the first item in the vector is the example hit
  }


impl From<&HitResults> for Slice{
    fn from(val: &HitResults) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for SigCategory").into()
    }
}

impl From<&UserValue> for HitResults{
    fn from(value: &UserValue) -> Self{
        let item: HitResults = rmp_serde::from_slice(value).expect("Deserialization error for SigCategory");
        item
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct SigCategory{
    pub signature: u32,  // index into structures vector in SearchResults 
    pub hits: Vec<i64>,  // Must be sorted in ascending order by e-value so that the first item in the vector is the example hit
  }


impl From<&SigCategory> for Slice{
    fn from(val: &SigCategory) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for SigCategory").into()
    }
}

impl From<&UserValue> for SigCategory{
    fn from(value: &UserValue) -> Self{
        let item: SigCategory = rmp_serde::from_slice(value).expect("Deserialization error for SigCategory");
        item
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub struct ResultsOverview{
    pub num_hits: i32,
    pub num_categories: i32,
    pub categories: Vec<SigCategory>,
    pub domains_contained: Vec<String>,
  }

#[derive(Serialize, Deserialize, Clone)]
pub struct SearchResults{
    pub succeeded: bool,
    pub message: String,
    pub depth: u32,
    pub root: i64,
    pub graph: HashMap<i64, Node>,
    pub hits: Vec<Hit>,
    pub hit_structures: Vec<u32>, // Which structure does each hit have
    pub structures: Vec<String>, // list of strings describing the domain structures of the hits
    pub domains_contained: Vec<String>,
    pub root_hits: Vec<SigCategory>
}
impl From<&SearchResults> for Slice{
    fn from(val: &SearchResults) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for SearchResults").into()
    }
}
impl From<&UserValue> for SearchResults{
    fn from(value: &UserValue) -> Self{
        let item: SearchResults = rmp_serde::from_slice(value).expect("Deserialization error for SearchResults");
        item
    }
}

#[derive(Serialize, Deserialize, Clone)]
struct DbDomain{
    domain: u32,  //numeric ID of the domain
    clan: u32, // numeric ID of the clan, 0xFFFFFFFF if none
    alifrom: u32, // Start of the hit to the domain
    alito: u32,  // End of the hit to the domain
    hmmfrom: u32, // Start of the hit to the HMM
    hmmto: u32, // End of the hit to the HMM
    eval: f64, // evalue of the hit
    full_match_start: bool,  // Was the domain a full match to the start of HMM
    full_match_end: bool,  // and/or th end
}

impl From<&DbDomain> for Vec<u8>{
    fn from(val: &DbDomain) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for Domain")
    }
}

impl From<&UserValue> for DbDomain{
    fn from(value: &UserValue) -> Self{
        let item: DbDomain = rmp_serde::from_slice(value).expect("Deserialization error for Domain");
        item
    }
}
#[derive(Serialize, Deserialize, Clone)]
struct AnnotatedSequence{
    name: String, 
    sequence: String,
    description: String,
    length: u32,
    taxid: i64,
    domains: Vec<DbDomain>,
    structure_domains: Vec<DbDomain>,
    real: bool,
}

impl From<&AnnotatedSequence> for Slice{
    fn from(val: &AnnotatedSequence) ->Self{
        rmp_serde::to_vec(&val).expect("Serialization error for AnnotatedSequence").into()
    }
}

impl From<&UserValue> for AnnotatedSequence{
    fn from(value: &UserValue) -> Self{
        let item: AnnotatedSequence = rmp_serde::from_slice(value).expect("Deserialization error for AnnotatedSequence");
        item
    }
}

fn count_hits(graph: &mut HashMap<i64, Node>, id: i64) -> Result<i64, String>  {
    let mut total: i64=0;   
    let children: Vec<i64>;
    if (id == -1)||(graph.is_empty()){ // empty graph
        return Ok(0);
    }
    if let Some(node) = graph.get(&id) {
        total += node.hits.len() as i64;
        children = node.children.clone();

    } else {
        return Err(format!("Node with taxid {} not found in graph in count_hits",id));
    }

    for child_id in children {
        match count_hits(graph, child_id){
            Ok(v) => total +=v,
            Err(msg) => return Err(msg),
        }
    }
    if let Some(node) = graph.get_mut(&id) {
        node.hits_below = total;
    }
    else{
        return Err(format!("Node with taxid {} not found in graph when looking for children in count_hits", id));
    }
    Ok(total)
}


#[frb(serialize)]
pub fn fetch_graph(annfile: String, domtblout_files: Vec<String>, eval_max: f64, eval_min: f64, dom_eval_max:f64, dom_eval_min: f64, file_type: DataFileType, 
    interpro_show_superfamily: bool, interpro_show_family: bool, interpro_show_domain: bool, interpro_show_repeat: bool, interpro_show_site: bool, 
    interpro_show_other: bool, interpro_show_pfam_names: bool) -> SearchResults{
   // println!("Starting fetch_graph");
    let mut results = SearchResults{
        succeeded: false,
        message: String::from(""),
        depth: 0,
        root: -1,
        graph: HashMap::new(),
        hits: Vec::new(),
        hit_structures: Vec::new(),
        structures: Vec::new(),
        domains_contained: Vec::new(),
        root_hits: Vec::new(),
    };

    // Make sure annfile is an existing fjall database before opening it.  fjall's open()
    // creates a new, empty database in any folder that doesn't already contain one, which
    // would leave fjall's files behind in whatever folder the user mistakenly selected.
    // fjall marks a database folder with a file named "version" (fjall::file::FJALL_MARKER,
    // which fjall doesn't export).
    if !std::path::Path::new(&annfile).join("version").is_file() {
        results.message = format!("{annfile} is not an annotations database");
        return results;
    }

    // open the database
    let db_config = Config::new(&annfile);
    let keyspace = match db_config.open() {
        Ok(ks) => ks,
        Err(e) => {
            results.message = "Error ".to_string() + &e.to_string()+ " opening database at " +   &annfile.to_string();
            return results
        }
    };

    // Load the annotated sequences
    if !keyspace.partition_exists("annotations"){
        results.message = "Couldn't find annotations data in database ".to_string() +&annfile;
        return results
    }
    // open the annotated sequence database
    let db = match keyspace.open_partition("annotations", PartitionCreateOptions::default()){
        Ok(v) =>v,
        Err(msg) => {
            results.message = "Failed to open annotations partition, even though it exists.  Error was: ".to_string() + &msg.to_string();
            return results;
        },
    };

    if !keyspace.partition_exists("domainidtoname"){
        // we're overwriting an existing database, so delete the partition first
        results.message = "Couldn't find domain ID to name data in database".to_string() +&annfile;
        return results
    }

    // Retrieve the clan ID->domain name mappings from the annotations DB
    let domain_db = match keyspace.open_partition("domainidtoname", PartitionCreateOptions::default()){
        Ok(v) => v,
        Err(msg) => {
            results.message = "Failed to open domainidtoname partition, even though it exists.  Error was: ".to_string() + &msg.to_string();
            return results;
        },
    };


    let domain_map = match create_domain_id_map(&domain_db){
        Ok(v) => v,
        Err(msg) => {
            results.message = "Couldn't create domain ID to name map from annotations database.  Error was: ".to_string() + &msg.to_string();
            return results;
        },
    };

    // Read all of the nodes into memory, and determine the root and depth of the tree
  if !keyspace.partition_exists("nodes"){
        // we're overwriting an existing database, so delete the partition first
        results.message = "Couldn't find nodes data in database".to_string() +&annfile;
        return results
    }
    let mut graph: HashMap<i64, Node>;
    let depth: u32;
    let graph_db = match keyspace.open_partition("nodes", PartitionCreateOptions::default()){
        Ok(v) =>v,
        Err(msg) => {
            results.message = "Failed to open nodes partition, even though it exists. Error was: ".to_string() + &msg.to_string();
            return results;
        }
    };

    let mut hits:Vec<Hit> = Vec::new();
    let mut hit_map:DashMap<String, Hit> = DashMap::with_shard_amount(1024);
    let root: i64;
    let mut num_domtbl_hits: i64 = 0;
    // load hits from the data files
    for domtbloutfile in domtblout_files{
       // println!("searching {}", domtbloutfile);
        match read_hits_from_file(&domtbloutfile,  &mut hit_map, eval_min, eval_max, dom_eval_min, dom_eval_max, &db, 
            &domain_map, &file_type){  
            Ok(v) => {
                        num_domtbl_hits += v;
            }
            Err(msg) => {
                results.message = msg;
                return results;
            },
        }
    }
 //   println!{"{}ms to read domtblout files", now.elapsed().as_millis()};
    // turn the hits into a sorted vector
    for item in hit_map.iter(){
        hits.push(item.value().clone());
    }
    // Break e-value ties by name so hit order is deterministic regardless of the
    // order the parallel parser inserted hits into the DashMap
    hits.sort_by(|a, b| a.seq_evalue.total_cmp(&b.seq_evalue).then_with(|| a.name.cmp(&b.name)));

  //  println!("{}ms to create sorted vector of hits", now.elapsed().as_millis());

    // create the list of domains hit so that we can assign colors
    results.domains_contained = create_domain_list(&hits);

    match build_graph_from_hits(& mut hits, &graph_db){
        Ok(v) =>{
            graph = v.0;
            depth = v.1;
            root = v.2;
        },
        Err(msg, )=>{
                results.message = "Error building graph: ".to_string() + &msg;
                return results;
            },
    }
 //   println!("{}ms to build graph from hits", now.elapsed().as_millis());
    let total_hits:i64; 
    match count_hits(&mut graph, root){
        Ok(v) =>{
            total_hits = v;
        }
        Err(msg) =>{
            results.message = "Error building graph: ".to_string()+&msg;
            return results;
        }
    }
 //   println!("Hits in domtbl(s): {}, in graph: {}, in list of hits {} ",num_domtbl_hits, total_hits, hits.len());


    // check that everyone agrees on how many hits there are
    if num_domtbl_hits != total_hits {
        results.message = "Error: number of hits in graph did not match number of hits in input files".to_string();
        return results;
    }
    if total_hits as usize != hits.len(){
        results.message = "Error: number of hits in hitlist didn't match number of counted hits".to_string();
        return results;
    }

    (results.structures, results.hit_structures) = compute_signatures(&hits, &interpro_show_superfamily, &interpro_show_family,
         &interpro_show_domain, &interpro_show_repeat, &interpro_show_site, &interpro_show_other, &interpro_show_pfam_names);
    if results.hit_structures.len() != hits.len(){
        results.message = "Error: number of hits in hit_structures didn't match number of counted hits".to_string();
        return results;
    }
    let temp:HitResults;
    match find_hits_below_node(root, &graph, &results.hit_structures){
        Ok(v) => temp=v,
        Err(msg) =>{
            results.message = msg;
            return results;
        }
    }
    results.succeeded = true;
    results.message = "Successfully read database".to_string();
    results.depth = depth;
    results.root = root;
    results.root_hits= temp.categories;
    results.graph = graph.into_iter().collect::<HashMap<i64, Node>>();
    results.hits = hits; // must be after call to find_hits_below_node because of borrow rules

    results
}


// Wrapper that calls the right read_hits function based on file type
fn read_hits_from_file(filename: &str, hits: &mut DashMap<String, Hit>, min_seq_evalue: f64, max_seq_evalue: f64, min_dom_evalue: f64, max_dom_evalue: f64, 
    annotation_db: &PartitionHandle, domain_map: &HashMap<u32, Dmap>, file_type: &DataFileType) -> Result<i64, String>{


    let file = match File::open(filename){
        Ok(f) => f,
        Err(e) => {
            return Err(format!("Error opening file {}: {}", filename, e));
        }
    };
    let mut reader = BufReader::with_capacity(1024*1024, file);
    let first_line = (& mut reader).lines().next();

    let inferred_filetype: DataFileType;
    match first_line{
        Some(Err(e)) => return Err(format!("Error reading first line of file {}: {}", filename, e)),
        
        Some(Ok(line)) => {
            let fields: Vec<&str> = line.split_whitespace().collect();

           if line.starts_with('#') && fields.len() > 3 && fields[2] == "full" && fields[3] == "sequence"{
                inferred_filetype = DataFileType::DomTblOut;
           }
           else{
                inferred_filetype = DataFileType::Blast;
           }
        }
        None => return Err(format!("File {} is empty", filename)),
    }

    if *file_type == DataFileType::DomTblOut || (*file_type == DataFileType::Infer && inferred_filetype == DataFileType::DomTblOut){
        match reader.rewind(){
            Ok(_v) =>{},
            Err(msg)=> return Err(format!("Unable to rewind input file, error was : {}", msg)),
        } // Back up to the start of the file
        read_hits_from_domtblout(filename, reader, hits, min_seq_evalue, max_seq_evalue, min_dom_evalue, max_dom_evalue, annotation_db, domain_map)
    }
    else{
        match reader.rewind(){
            Ok(_v) =>{},
            Err(msg)=> return Err(format!("Unable to rewind input file, error was : {}",msg)),
        } // Back up to the start of the file
        read_hits_from_blast(filename, reader, hits, min_seq_evalue, max_seq_evalue, annotation_db, domain_map)
    }
}

// Read the hits from a HMMER domtblout file
fn read_hits_from_domtblout(filename: &str, reader: BufReader<File>, hits: &mut DashMap<String, Hit>, min_seq_evalue: f64, max_seq_evalue: f64, min_dom_evalue: f64, max_dom_evalue: f64,
annotation_db: &PartitionHandle, domain_map: &HashMap<u32, Dmap> ) -> Result<i64, String>{
    // domain_map should be safe as a HashMap because it doesn't get modified in this code

    let hit_count = AtomicI64::new(0);
    let err_msg = Arc::new(Mutex::new(String::new()));
    // Parse the lines in the domtblout file


        // Read the whole file up front so that I/O and UTF-8 errors are reported rather than silently skipped
        let lines: Vec<String> = reader
            .lines()
            .collect::<Result<_, _>>()
            .map_err(|e| format!("Error reading {}: {}", filename, e))?;

        lines.par_iter().for_each(|line| {
        if !line.starts_with('#') && !line.trim().is_empty() { // Skip comment lines
        let my_err_msg = Arc::clone(&err_msg);

        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 23 {
            let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
            if msg.is_empty() { // haven't already found an error
                *msg = format!("Unable to parse {} as domtblout file due to malformed line {}", filename, line);
            }
            drop(msg);  // Unlock the mutex
            
        }
        else{
            let mut error_found= false;
            let target_name = fields[0].to_string();
            let target_length: u32 = match fields[2].parse(){
                Err(e) => {
                    let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse tlen field of {} in line {} of {}", e, fields[2], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
                    0                    
                },
                Ok(v) => v,
            };
            let query_name = fields[3].to_string();
            let hmm_length:u32 = match fields[5].parse(){
                Err(e) => {
                    let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse hmm_length field of {} in line {} of {}", e, fields[5], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
                    0                    
                },
                Ok(v) => v,
            };
            let seq_evalue: f64 = match fields[6].parse(){
                Ok(v) => v,
                Err(e) => {//errmsg = format!("Error parsing seq_evalue in file {}: {}", filename, e);
                    let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse seq_evalue field of {} in line {} of {}", e, fields[6], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
                    0.0
                }
            };

            let seq_start: u32 = match fields[17].parse(){
                Ok(v) => v,
                Err(e) => {//errmsg = format!("Error parsing seq_start in file {}: {}", filename, e);
                let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse seq_start field of {} in line {} of {}", e, fields[17], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
                0},
            };
        
            let seq_end: u32 = match fields[18].parse(){
                Ok(v) => v,
                Err(e) =>{
                    let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse seq_end field of {} in line {} of {}", e, fields[18], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
                0}
            }; 

            let hmm_start: u32 = match fields[15].parse(){
                Ok(v) => v,
                Err(e) => {
                    let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                        if msg.is_empty() { // haven't already found an error
                            *msg = format!("Error {} encountered when trying to parse hmm_start field of {} in line {} of {}", e, fields[15], line, filename);
                            error_found = true;
                        }
                    drop(msg);  // Unlock the mutex
                0},
            };

        let hmm_end: u32 = match fields[16].parse(){
            Ok(v) => v,
            Err(e) => {
                let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse hmm_end field of {} in line {} of {}", e, fields[16], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
            0},
        };

        let dom_evalue: f64= match fields[12].parse(){
            Ok(v) => v,
            Err(e) => {let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse dom_evalue field of {} in line {} of {}", e, fields[12], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
            0.0}   ,
        };
        
        if !error_found && seq_evalue >= min_seq_evalue.into() && seq_evalue <= max_seq_evalue.into() && dom_evalue >= min_dom_evalue.into() && dom_evalue <= max_dom_evalue.into(){
            // This parsed correctly and is a reportable hit
            hit_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            // build the domain for this hit
            let domain = Domain {
                name: query_name.clone(),
                clan: String::new(), // Clan information not available for queries
                description: String::new(), // Description information not available for queries
                hmm_length,  // HMM length not available for queries
                seq_start,
                seq_end,
                hmm_start,
                hmm_end, 
                dom_evalue,
                full_match_start: hmm_start == 1,
                full_match_end: hmm_end==hmm_length,
                from_blast: false,
                source: AnnotationType::Hmmer,
    // fields below here are only used for Interpro annotations
                    ip_short: "".to_string(),
                    ip_long: "".to_string(),
                    pfam_name: "".to_string(),
                    i_type: IEntryType::Other,     
            }; 

            // assume that the common case is that a search only finds one hit to each sequence, so go ahead and build the Hit
            // data structure before we see if there's already one.  This will simplify the DashMap access and reduce the
            // amount of time we hold locks, at the cost of redundant work when there are multiple hits to a sequence

            // get the annotated sequence from the db that corresponds to the target
            let seq_ann = match lookup_sequence(annotation_db, &target_name, target_length, &my_err_msg){
                Some(s) => s,
                None => return, // error recorded; the whole load will fail
            };

            // Convert the sequence's domain lists from database format into viewer format
            let our_domains = db_domains_to_domains(&seq_ann.domains, domain_map);
            let structure_domains = db_domains_to_domains(&seq_ann.structure_domains, domain_map);

            // Create a hit structure for the hit that this domtblout line described
            let hit = Hit {
                name: target_name.clone(),
                taxid: seq_ann.taxid,
                seq_length: seq_ann.sequence.len() as u32,  // Do this first to avoid borrow-after-move errors
                sequence: seq_ann.sequence,
                description: seq_ann.description,
                seq_evalue: seq_evalue as f64,
                structure_domains,
                domains: our_domains, // For simplicity, just include the one domain
                queries: vec![domain.clone()], // one hit
            };
            // Now, either put the new hit in the database or modify the existing one
            { // Create a block so that the fetched entry gets dropped as fast as possible
                // https://github.com/xacrimon/dashmap/issues/169 describes this pattern for insert-or-modify
                hits.entry(seq_ann.name).and_modify(|existing_hit| {
                    existing_hit.queries.push(domain.clone());
                    if existing_hit.seq_evalue > hit.seq_evalue{
                        existing_hit.seq_evalue = hit.seq_evalue;
                    }
                    if existing_hit.seq_length < hit.seq_length{
                            existing_hit.seq_length = hit.seq_length;
                            existing_hit.sequence = hit.sequence.clone();
                            // copy the structure domains and domains over so that the hit draws correctly
                            // This should be rare (only happens on hits not in the database), 
                            // so the time for the clone shouldn't matter
                            existing_hit.structure_domains = hit.structure_domains.clone();
                            existing_hit.domains = hit.domains.clone();
                        }
                    hit_count.fetch_add(-1,std::sync::atomic::Ordering::SeqCst); // we aren't adding a new hit after all
                }  ).or_insert(hit);  // entry has a write guard on its shard to prevent concurrency issues

            }

        }// closes if that decides if reportable hit
    }// closes if that detects line with not enough fields
    } // closes if that skips comment lines
  }); // closes parallel iterator over lines in file
  // closes loop over lines in domtblout file
    let msg = err_msg.lock().unwrap();
    if msg.is_empty(){ // no error detected
        Ok(hit_count.load(std::sync::atomic::Ordering::SeqCst))
    }
    else{
        Err((*msg).clone())
    }
}

fn read_hits_from_blast(filename: &str, reader: BufReader<File>, hits: &mut DashMap<String, Hit>, min_seq_evalue: f64, max_seq_evalue: f64,
annotation_db: &PartitionHandle, domain_map: &HashMap<u32, Dmap> ) -> Result<i64, String>{
    // domain_map should be safe as a HashMap because it doesn't get modified in this code

    let hit_count = AtomicI64::new(0);
    let err_msg = Arc::new(Mutex::new(String::new()));
 

        // Read the whole file up front so that I/O and UTF-8 errors are reported rather than silently skipped
        let lines: Vec<String> = reader
            .lines()
            .collect::<Result<_, _>>()
            .map_err(|e| format!("Error reading {}: {}", filename, e))?;

        lines.par_iter().for_each(|line| {
        if !line.starts_with('#') && !line.trim().is_empty() { // Skip comment lines
          let my_err_msg = Arc::clone(&err_msg);
     //   println!("Examining line {}", line);
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 12 {
            let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
            if msg.is_empty() { // haven't already found an error
                *msg = format!("Unable to parse {} as BLAST tabular output file due to malformed line {}", filename, line);
            }
            drop(msg);  // Unlock the mutex
        }

        else{
        let target_name = fields[1].to_string();
        let query_name = fields[0].to_string();
        let hmm_length:u32 = 0xFFFFF; // Not available from BLAST
            let mut error_found = false;
        let seq_evalue: f64 = match fields[10].parse(){
            Ok(v) => v,
            Err(e) => {
                    let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse seq_evalue field of {} in line {} of {}", e, fields[10], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
                0.0
            }
        };
        //println!("fields[10]: {} ", fields[10]);
        //println!("seq_evalue: {} ", seq_evalue);
        let seq_start: u32 = match fields[8].parse(){
            Ok(v) => v,
            Err(e) => {let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse seq_start field of {} in line {} of {}", e, fields[8], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
            0},
        };
        
        let seq_end: u32 = match fields[9].parse(){
            Ok(v) => v,
            Err(e) => {let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse seq_end field of {} in line {} of {}", e, fields[9], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
            0}
        }; 

        let hmm_start: u32 = match fields[6].parse(){
            Ok(v) => v,
            Err(e) => {let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse hmm_start field of {} in line {} of {}", e, fields[6], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
            0},
        };

        let hmm_end: u32 = match fields[7].parse(){
            Ok(v) => v,
            Err(e) => {let mut msg = my_err_msg.lock().unwrap(); // get the lock on the error message
                    if msg.is_empty() { // haven't already found an error
                        *msg = format!("Error {} encountered when trying to parse hmm_end field of {} in line {} of {}", e, fields[7], line, filename);
                        error_found = true;
                    }
                    drop(msg);  // Unlock the mutex
            0},
        };

        //BLAST doesn't report a domain evalue, so just use the seq evalue
        let dom_evalue: f64= seq_evalue;
        
        if !error_found && (seq_evalue >= min_seq_evalue.into()) && (seq_evalue <= max_seq_evalue.into()){ //BLAST doesn't have domain e-values
            // This is a reportable hit
            hit_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            // build the domain for this hit
            let domain = Domain {
                name: query_name.clone(),
                clan: String::new(), // Clan information not available for queries
                description: String::new(), // Description information not available for queries
                hmm_length,  // HMM length not available for queries
                seq_start,
                seq_end,
                hmm_start,
                hmm_end, 
                dom_evalue,
                full_match_start: true, // Don't have HMM information from BLAST, so assume full match
                full_match_end: true,   // ditto
                from_blast: true,
                source: AnnotationType::Other,
    // fields below here are only used for Interpro annotations
                ip_short: "".to_string(),
                ip_long: "".to_string(),
                pfam_name: "".to_string(),
                i_type: IEntryType::Other,        
            }; 

            // assume that the common case is that a search only finds one hit to each sequence, so go ahead and build the Hit
            // data structure before we see if there's already one.  This will simplify the DashMap access and reduce the
            // amount of time we hold locks, at the cost of redundant work when there are multiple hits to a sequence

            // get the annotated sequence from the db that corresponds to the target.  BLAST's
            // standard tabular output doesn't give the subject's length, so a sequence that's
            // missing from the database is assumed to end where this alignment does (whichever
            // way round the coordinates are); later lines that reach further lengthen it.
            let seq_ann = match lookup_sequence(annotation_db, &target_name, seq_start.max(seq_end), &my_err_msg){
                Some(s) => s,
                None => return, // error recorded; the whole load will fail
            };

            // Convert the sequence's domain lists from database format into viewer format
            let our_domains = db_domains_to_domains(&seq_ann.domains, domain_map);
            let structure_domains = db_domains_to_domains(&seq_ann.structure_domains, domain_map);

            // Create a hit structure for the hit that this domtblout line described
            let hit = Hit {
                name: target_name.clone(),
                taxid: seq_ann.taxid,
                seq_length: seq_ann.sequence.len() as u32,  // Do this first to avoid borrow-after-move errors
                sequence: seq_ann.sequence,
                description: seq_ann.description,
                seq_evalue: seq_evalue as f64,
                structure_domains,
                domains: our_domains, // For simplicity, just include the one domain
                queries: vec![domain.clone()], // one hit
            };

            // Now, either put the new hit in the database or modify the existing one
            { // Create a block so that the fetched entry gets dropped as fast as possible
                // https://github.com/xacrimon/dashmap/issues/169 describes this pattern for insert-or-modify
                hits.entry(seq_ann.name).and_modify(|existing_hit| {
                    existing_hit.queries.push(domain.clone());
                    if existing_hit.seq_evalue > hit.seq_evalue{
                        existing_hit.seq_evalue = hit.seq_evalue;
                    }
                    if existing_hit.seq_length < hit.seq_length{
                            existing_hit.seq_length = hit.seq_length;
                            existing_hit.sequence = hit.sequence.clone();
                            // copy the structure domains and domains over so that the hit draws correctly
                            // This should be rare (only happens on hits not in the database), 
                            // so the time for the clone shouldn't matter
                            existing_hit.structure_domains = hit.structure_domains.clone();
                            existing_hit.domains = hit.domains.clone();
                        }
                    hit_count.fetch_add(-1,std::sync::atomic::Ordering::SeqCst); // we aren't adding a new hit after all
                }  ).or_insert(hit); 
            }

        } // closes if that decides if reportable hit
    }
    }
});

let msg = err_msg.lock().unwrap();
    if msg.is_empty(){ // no error detected
        Ok(hit_count.load(std::sync::atomic::Ordering::SeqCst))
    }
    else{
        Err((*msg).clone())
    }
}


// Assumes the hits vector is sorted in ascending order by e-value
// builds a graph from the list of hits
fn build_graph_from_hits(hits: &mut Vec<Hit>, graph_db: &PartitionHandle)-> Result<(HashMap<i64, Node>, u32, i64), String> {
    let mut root:i64 = UNKNOWN_TAXID;
    let mut depth: u32 = 0;
    let mut ret_graph:HashMap<i64, Node> = HashMap::new();

    for (hit_num, hit) in hits.iter_mut().enumerate(){
        let hit_num = hit_num as i64;
        if hit.taxid == UNKNOWN_TAXID{ // We didn't have a taxonomy ID for this hit, skip it, it will be patched to 
        // hang off the root node later
            continue;            
        }
        if ret_graph.contains_key(&hit.taxid){ // simple case, just add this hit to the node in the graph
                let node = ret_graph.get_mut(&hit.taxid).unwrap();
                node.hits.push(hit_num);
            }
            else{ // Need to fetch the appropriate node and possibly all its parents from the graph db
                let res1 = match graph_db.get(hit.taxid.to_string()){
                    Err(why) => return Err(format!("Error looking up taxid {} in graph DB, reason was: {}", hit.taxid, why)),
                    Ok(d) => d,
                };
                let mut node: Node = match res1{
                    Some(d) => match rmp_serde::from_slice(&d){
                            Ok(d) => d,
                            Err(msg) => return Err(format!("Error deserializing graph node, message was {}.", msg)),
                        },
                    None => { // If the hit's taxid isn't in the node DB, set it to UNKNOWN_TAXID.
                        // it'll be patched to hang off the root node later
                        hit.taxid = UNKNOWN_TAXID;
                        continue;
                    },
                };
                if node.ranknum >= depth {
                    depth = node.ranknum+1;
                }
                if node.parent == node.taxid{
                    root = node.taxid;
                }
                node.children = Vec::new(); // we'll build new children list as we go for the pruned DB
                node.hits = vec![hit_num];
                ret_graph.insert(hit.taxid, node.clone());
    //            println!("Adding taxid {} to graph in main step", seq_ann.taxid);

                // Now, make sure all of the node's parents are in the graph
                while !ret_graph.contains_key(&node.parent){
                    let res1 = match graph_db.get(node.parent.to_string()){
                    Err(why) => return Err(format!("Error looking up taxid {} in graph DB, reason was: {}", node.parent, why)),
                    Ok(d) => d,
                    };
                    let mut parent: Node = match res1{
                        Some(d) => match rmp_serde::from_slice(&d){
                                Ok(d) => d,
                                Err(msg) => return Err(format!("Error deserializing graph node, message was {}.", msg)),
                        },
                        None => return Err(format!("Couldn't find taxid {} in node DB, possible corrupt annotations database", node.parent)),
                    };
                    if parent.taxid == parent.parent{
                        root = parent.taxid;
                    }
                    parent.children = vec!(node.taxid); // we'll build the pruned tree as we go
                    parent.hits = Vec::new(); // Make sure this is empty to start with
                    ret_graph.insert(parent.taxid, parent.clone());
     //               println!("Adding taxid {} to graph in parent chain", parent.taxid);
                    node = parent;  // on to the next level up
                }

                //When we get here, either we've found some ancestor of the node or we've hit the root.
                if node.parent != node.taxid{ // we aren't at the root, but we know that the parent node is in the graph 
                    let parent = ret_graph.get_mut(&node.parent).unwrap();
                    parent.children.push(node.taxid); // add the node to the parent's child list 
                }   
            }
    }
    if root == UNKNOWN_TAXID{ // None of the hits had taxa that were in the taxonomy, find the root
        // of the taxonomy so we can put all hits there
        if let Ok(first_node_option) = graph_db.first_key_value(){
            if let Some((_, first_node_handle)) = first_node_option{
                let mut node:Node = match rmp_serde::from_slice(&first_node_handle){
                    Ok(d) => d,
                    Err(msg) => return Err(format!("Error deserializing graph node, message was {}.", msg)),
                };

                while node.parent != node.taxid{ // we aren't at the root, go up
                    let res1 = match graph_db.get(node.parent.to_string()){
                        Err(why) => return Err(format!("Error looking up taxid {} in graph DB, reason was: {}", node.parent, why)),
                        Ok(d) => d,
                        };
                        let parent: Node = match res1{
                            Some(d) => match rmp_serde::from_slice(&d){
                                Ok(d) => d,
                                Err(msg) => return Err(format!("Error deserializing graph node, message was {}.", msg)),
                        },
                        None => return Err(format!("Couldn't find taxid {} in node DB", node.parent)),
                    };
                    node = parent;  // on to the next level up
                }
                node.children = Vec::new();
                node.hits = Vec::new();
                root= node.taxid;
                depth = 1;
                ret_graph.insert(node.taxid, node); // Put the root node of the taxonomy in the graph
            }
            else{
                let fake_root = Node{
                    taxid: 1,
                    parent: 1,
                    ranknum: 0,
                    rank: "root".to_string(),
                    name: "root".to_string(),
                    children: Vec::new(),
                    hits: Vec::new(),
                    hits_below: 0,
                    my_arc_start: 0.0,
                    my_arc_end: 0.0,
                };
                ret_graph.insert(fake_root.taxid, fake_root);
                root = 1;
            }
        }
        else{
            let fake_root = Node{
                taxid: 1,
                parent: 1,
                ranknum: 0,
                rank: "root".to_string(),
                name: "root".to_string(),
                children: Vec::new(),
                hits: Vec::new(),
                hits_below: 0,
                my_arc_start: 0.0,
                my_arc_end: 0.0,
            };
            ret_graph.insert(fake_root.taxid, fake_root);
            root = 1;
        }
    }
    // go back over the hits and set the taxids of any nodes that we didn't have taxids for to be the root of the graph
    let root_node = ret_graph.get_mut(&root).unwrap();

    for (hit_num, hit) in hits.iter_mut().enumerate(){
        let hit_num=hit_num as i64;
        if hit.taxid == UNKNOWN_TAXID{
            hit.taxid = root;                
            root_node.hits.push(hit_num);
        }
    }
    Ok((ret_graph, depth, root))
}


// Given a list of the sequences one or more searches hit, creates a list of the domains that the search hit, sorted by
// descending order of number of hits to the domain
fn create_domain_list(hits: &Vec<Hit>) -> Vec<String>{
    let mut domain_map:HashMap<String, u64> = HashMap::new();
    for hit in hits{
        for domain in &hit.queries{ // Count all the queries that hit the sequence
            match domain_map.get_mut(&domain.name){
                Some(v) => *v += 1,
                None => {
                    domain_map.insert(domain.name.clone(), 1);
                }
            }
        }
        for domain in &hit.domains{ // Count all the domains that hit the sequence
            match domain_map.get_mut(&domain.name){
                Some(v) => *v += 1,
                None => {
                    domain_map.insert(domain.name.clone(), 1);
                }
            }
        }
    }


    let mut domains:Vec<(String, u64)> = domain_map.into_iter().collect();
    domains.sort_by_key(|x| (Reverse(x.1), x.0.clone()));
    let mut result = Vec::new();
    for (name, _) in domains{
        result.push(name);
    }
    result
}


// Generates a string representing the domain structure of a sequence
// Requires that the domains in its input vector are sorted in ascending 
// order by start position within the sequence
fn domains_to_structure(domains: &Vec<Domain>, interpro_show_superfamily: &bool, interpro_show_family: &bool, interpro_show_domain: &bool, interpro_show_repeat: &bool, interpro_show_site: &bool, 
    interpro_show_other: &bool, interpro_show_pfam_names: &bool)->String{
    if domains.is_empty(){
        // sequence contained no standard domains
        return "No Annotated Domains".to_string();
       //println!("Warning: sequence contained no standard domains, returning 'None' as structure");
    }

    let mut structure = "".to_string();
    let mut sorted_domains:Vec<Domain> = domains.clone();
    sorted_domains.sort_by_key(|d| d.seq_start);
    for domain in sorted_domains{
      //  println!(" Examining domain {} with stype {:?} for structure", domain.name, domain.i_type);
        if domain.source == AnnotationType::Interpro { 
            // see if we want to include this type of interpro data
            if (domain.i_type == IEntryType::Superfamily)&&(!*interpro_show_superfamily){
                continue;
            }
            if (domain.i_type == IEntryType::Family)&&(!*interpro_show_family){
                continue;
            }
            if (domain.i_type == IEntryType::Domain)&&(!*interpro_show_domain){
                continue;
            }
            if (domain.i_type == IEntryType::Repeat)&&(!*interpro_show_repeat){
                continue;
            }
            if (domain.i_type == IEntryType::Site)&&(!*interpro_show_site){
                continue;
            }
            if (domain.i_type == IEntryType::Other)&&(!interpro_show_other){
                continue;
            }
        }
       // println!(" Adding domain {} with type {:?} to structure", domain.name, domain.i_type);
        if !structure.is_empty(){
            // There's already at least one domain in it
            structure.push_str(", ");
        }
        if(*interpro_show_pfam_names) && (domain.source == AnnotationType::Interpro) && (!domain.pfam_name.is_empty()){
            structure.push_str(&domain.pfam_name);
        }
        else{
        structure.push_str(&domain.name);
        }
    }
  //  print!(" {}, show_superfamily={}, show_family={}, show_domain={}, show_repeat={}\n", structure, interpro_show_superfamily, interpro_show_family, interpro_show_domain, interpro_show_repeat);
    if structure == "" { //all domains masked
          return "No Annotated Domains".to_string();
    }
    structure    
}

// Given a list of hits, finds the set of domain signatures for those hits and creates a string 
// describing each domain signature.  Returns those signatures.
// Assigns each hit to a signature, represented as an index into the array of signatures and returns that. 
fn compute_signatures(hits: &Vec<Hit>, interpro_show_superfamily: &bool, interpro_show_family: &bool, interpro_show_domain: &bool, interpro_show_repeat: &bool, interpro_show_site: &bool, 
    interpro_show_other: &bool, interpro_show_pfam_names: &bool) -> (Vec<String>, Vec<u32>){
    let mut hit_map:HashMap<String, u32> = HashMap::new();
    let mut structures:Vec<String> = Vec::new();
    let mut hit_structures:Vec<u32> = Vec::new();
    let mut current_signature:u32= 0;

    for hit in hits{
       // print!("{}", hit.name);
        let structure = domains_to_structure(&hit.structure_domains, interpro_show_superfamily, interpro_show_family, interpro_show_domain, 
            interpro_show_repeat, interpro_show_site, interpro_show_other, interpro_show_pfam_names);
        match hit_map.get(&structure){
            Some(sig_number) => { // We already have a category for this signature, so assign the hit to that category
                hit_structures.push(*sig_number);
            },
            None=> { // need to create a now category
                hit_map.insert(structure.clone(), current_signature); // use hash_map for fast searching
                structures.push(structure); // keep ordered list of structure strings
                hit_structures.push(current_signature); // assign the hit to the new category
                current_signature +=1;
            }
        }
    }

    // sanity check
    debug_assert!(hits.len() == hit_structures.len());  // should be one hit_structure for every hit
    debug_assert!(hit_map.len() == current_signature as usize);  // number of structures should equal the number of the next structure we'd create
    // even if there are no hits in the list
    // This should work even if none of the hits have domain structures    


(structures, hit_structures)
}


// Given a graph, the root of the sub-tree to examine, and a list of the structure numbers for each hit, 
// finds all of the hits to nodes at or below the root and organizes them into categories by domain structure.
// The resulting Vec<SigCategory> is sorted in descending order by number of hits to each category, while
// the hits in each category are sorted by hit number, causing them to be sorted by e-value
#[frb(sync)]
#[frb(serialize)]
pub fn find_hits_below_node(root: i64, graph: &HashMap<i64, Node>, hit_structures: &Vec<u32>) -> Result<HitResults, String>{
    let mut hits: Vec<i64> = Vec::new(); 
    collect_hits(&root, graph, &mut hits)?;
    hits.sort(); // sorting the list of hits by # has the effect of sorting the hits by e-value
//println!("1, and we have {} hits, and hit_structures has {} values", hits.len(), hit_structures.len());
    // build the set of categories as a HashMap for fast lookup, turn into vector later
    let mut category_map: HashMap<u32, SigCategory> = HashMap::new();
//println!("about to start iterator over hits");
    for hit in &hits{
  //     println!("Processing hit {} with structure {}", hit, hit_structures[*hit as usize]);
        if let Some(key) = hit_structures.get(*hit as usize){
            if category_map.contains_key(key){
    //        println!("Adding to existing category for signature {}", hit_structures[*hit as usize]);
            // We already have an appropriate category for this hit, so just add this hit to the list
                if let Some(cat) = category_map.get_mut(&hit_structures[*hit as usize]){
                    cat.hits.push(*hit);
                }
            }
            else{
            // need to create a new category
      //     println!("Creating new category for signature {}", hit_structures[*hit as usize]);
                let category = SigCategory{signature: hit_structures[*hit as usize],
                    hits: vec![*hit],
                };
                category_map.insert(hit_structures[*hit as usize],category);
            }
        }
        else{
            return Err(format!("Invalid hit {} found in find_hits_below_node", *hit));
        }
    }
//println!("2");
    // now, convert the HashMap into a vector and sort by #hits
    let mut categories: Vec<SigCategory> = Vec::new();
    for (_id, category) in category_map{
        categories.push(category);
    }
//println!("3");
    categories.sort_by_key(|x| (Reverse(x.hits.len()), x.signature));
    let res: HitResults = HitResults{
        categories: categories,
        hits: hits,
    };
    Ok(res)
}

// traverses the graph starting at root and gathers all of the hits at root or below into a single list
pub fn collect_hits(root: &i64, graph: &HashMap<i64, Node>, hits: &mut Vec<i64>) -> Result<(), String>{
    if (*root == -1) || graph.is_empty(){
        // empty graph
        return Ok(());
    }
    let node = graph
        .get(root)
        .ok_or_else(|| format!("Invalid node index {} found in collect_hits", root))?;
    hits.extend_from_slice(&node.hits);  // hits assigned directly to this node
    for child in &node.children{  // and everything below it
        collect_hits(child, graph, hits)?;
    }
    Ok(())
}

// A stand-in for a sequence that isn't in the annotation database.  It carries one
// placeholder domain covering the whole sequence, whose ID isn't in the domain map, so
// db_domains_to_domains names it "Sequence not in annotation database" and the hit is
// grouped under that structure.  eval = MAX tells the viewer that it has no real
// e-value or HMM data.  Used by both the HMMER and BLAST readers so that missing
// sequences look the same whichever kind of search found them.
fn placeholder_sequence(name: &str, length: u32) -> AnnotatedSequence {
    let domain = DbDomain {
        domain: PLACEHOLDER_DOMAIN_ID,
        clan: PLACEHOLDER_CLAN_ID,
        alifrom: 1,
        alito: length,
        hmmfrom: 1,
        hmmto: length,
        eval: MAX,
        full_match_start: true,
        full_match_end: true,
    };
    AnnotatedSequence {
        name: name.to_string(),
        sequence: "X".repeat(length as usize),
        description: String::new(),
        length,
        taxid: UNKNOWN_TAXID, // patched to the graph root in build_graph_from_hits
        domains: vec![domain.clone()],
        structure_domains: vec![domain],
        real: false,
    }
}

// Fetches target_name's annotations from the database.  A sequence that isn't in the
// database gets a placeholder placeholder_length residues long.  A read or decode error
// is recorded in err_msg (unless an earlier error already was) and returns None, so a
// damaged database fails the load with a message rather than every hit silently
// appearing to be missing from it.
fn lookup_sequence(annotation_db: &PartitionHandle, target_name: &str, placeholder_length: u32,
    err_msg: &Mutex<String>) -> Option<AnnotatedSequence> {
    let error = match annotation_db.get(target_name) {
        Ok(None) => return Some(placeholder_sequence(target_name, placeholder_length)),
        Ok(Some(d)) => match rmp_serde::from_slice(&d) {
            Ok(seq) => return Some(seq),
            Err(e) => format!("Error decoding sequence {} from the annotation database: {}", target_name, e),
        },
        Err(e) => format!("Error reading sequence {} from the annotation database: {}", target_name, e),
    };
    let mut msg = err_msg.lock().unwrap();
    if msg.is_empty() {
        *msg = error;
    }
    None
}

// Converts a list of domains from the annotation database's compact format into the
// format the viewer uses, looking up each domain's name and metadata in domain_map.
// Domains whose ID isn't in domain_map (e.g. the placeholder domain added for sequences
// that aren't in the annotation database) get a "Sequence not in annotation database" entry.
fn db_domains_to_domains(db_domains: &[DbDomain], domain_map: &HashMap<u32, Dmap>) -> Vec<Domain>{
    db_domains.iter().map(|db_domain| {
        let ddata = match domain_map.get(&db_domain.domain) {
            None => Dmap{
                domain: PLACEHOLDER_DOMAIN_ID,
                // Only placeholder_sequence's domain means the sequence itself is missing;
                // any other unknown ID is a real annotation the domain table lacks.
                name: if db_domain.domain == PLACEHOLDER_DOMAIN_ID {
                    "Sequence not in annotation database".to_string()
                } else {
                    format!("Unknown domain (ID {})", db_domain.domain)
                },
                description: "".to_string(),
                clan_name: "".to_string(),
                hmm_length: 0,
                source: AnnotationType::Other,
                ip_short: "".to_string(),
                ip_long: "".to_string(),
                pfam_name: "".to_string(),
                i_type: IEntryType::Other,
            },
            Some(v) => v.clone(),
        };
        Domain{
            name: ddata.name,
            clan: ddata.clan_name,
            description: ddata.description,
            hmm_length: ddata.hmm_length,
            seq_start: db_domain.alifrom,
            seq_end: db_domain.alito,
            hmm_start: db_domain.hmmfrom,
            hmm_end: db_domain.hmmto,
            dom_evalue: db_domain.eval,
            full_match_start: db_domain.full_match_start,
            full_match_end: db_domain.full_match_end,
            from_blast: false,
            source: ddata.source,
            // fields below here are only used for Interpro annotations
            ip_short: ddata.ip_short,
            ip_long: ddata.ip_long,
            pfam_name: ddata.pfam_name,
            i_type: ddata.i_type,
        }
    }).collect()
}

fn create_domain_id_map(db: &fjall::PartitionHandle) -> Result<HashMap<u32, Dmap>, String>{
    let mut map:HashMap<u32, Dmap> = HashMap::new();
    for key in db.keys(){ // This would be dangerous if we didn't know that the domainidtoname partition didn't 
    // have a limited number of entries
        let keybody = match key{
            Err(why) => return Err("Error reading value from domainid data. Reason was: ".to_string() + &why.to_string()),
            Ok(k) => k,
        };

        let res1 = match db.get(keybody){
            Err(why) => return Err("Error reading data from domainid data. Reason was: ".to_string() + &why.to_string()),
            Ok(d) => d,
        };
        let ddata:Dmap = match res1{
            Some(d) => match rmp_serde::from_slice(&d){
                Err(why) => return Err("Deserialization error for Dmap: ".to_string() + &why.to_string()),
                Ok(v) =>v,
            },
            None => {return Err("Couldn't find domain that we know exists in annotations DB".to_string());},
        };

        map.insert(ddata.domain, ddata.clone());

    }
   Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Pointing fetch_graph at a folder that isn't a fjall database must fail
    // without creating fjall's files in that folder.
    #[test]
    fn fetch_graph_rejects_non_database_folder_without_writing() {
        // A fresh, uniquely named folder, removed when `dir` is dropped (even if
        // an assertion fails)
        let dir = tempfile::tempdir().unwrap();
        let results = fetch_graph(dir.path().to_string_lossy().to_string(), vec![], f64::MAX, 0.0, f64::MAX, 0.0,
            DataFileType::Infer, true, true, true, true, true, true, true);
        let entries = std::fs::read_dir(dir.path()).unwrap().count();
        assert!(!results.succeeded);
        assert!(results.message.contains("is not an annotations database"), "{}", results.message);
        assert_eq!(entries, 0, "fetch_graph created files in a non-database folder");
    }

    // An empty annotation database (so every hit is "not in the database"), plus the
    // temporary folder holding it, which must outlive the returned handles.
    fn empty_annotations_db() -> (tempfile::TempDir, fjall::Keyspace, PartitionHandle) {
        let dir = tempfile::tempdir().unwrap();
        let keyspace = Config::new(dir.path().join("db")).open().unwrap();
        let annotations = keyspace.open_partition("annotations", PartitionCreateOptions::default()).unwrap();
        (dir, keyspace, annotations)
    }

    // Reads `contents` as a search result file of the given type.
    fn read_hits(dir: &tempfile::TempDir, contents: &str, file_type: DataFileType, db: &PartitionHandle)
        -> Result<DashMap<String, Hit>, String> {
        let path = dir.path().join("hits.txt");
        std::fs::write(&path, contents).unwrap();
        let mut hits = DashMap::new();
        read_hits_from_file(path.to_str().unwrap(), &mut hits, 0.0, f64::MAX, 0.0, f64::MAX, db,
            &HashMap::new(), &file_type)?;
        Ok(hits)
    }

    // Checks that a hit is a "not in annotation database" placeholder of the given length.
    fn assert_placeholder(hit: &Hit, length: u32) {
        assert_eq!(hit.seq_length, length);
        assert_eq!(hit.sequence.len(), length as usize);
        for domains in [&hit.domains, &hit.structure_domains] {
            assert_eq!(domains.len(), 1);
            assert_eq!(domains[0].name, "Sequence not in annotation database");
            assert_eq!((domains[0].seq_start, domains[0].seq_end), (1, length));
            assert_eq!(domains[0].dom_evalue, f64::MAX);
        }
    }

    const DOMTBLOUT_LINE: &str = "seqA - 300 PF00001 - 120 1e-20 50.0 0.1 1 1 1e-21 1e-21 49.0 0.1 1 120 10 130 5 135 0.95 desc\n";

    // A HMMER hit to a sequence missing from the database gets a placeholder as long as
    // the target length that domtblout reports.
    #[test]
    fn domtblout_hit_missing_from_database_gets_placeholder() {
        let (dir, _keyspace, db) = empty_annotations_db();
        let hits = read_hits(&dir, DOMTBLOUT_LINE, DataFileType::DomTblOut, &db).unwrap();
        assert_placeholder(&hits.get("seqA").unwrap(), 300);
    }

    // A BLAST hit to a missing sequence gets the same kind of placeholder, as long as the
    // furthest alignment end seen; a later line reaching further lengthens it, and
    // reversed subject coordinates are handled.
    #[test]
    fn blast_hit_missing_from_database_gets_placeholder() {
        let (dir, _keyspace, db) = empty_annotations_db();
        let contents = "query1 seqB 90.0 100 10 0 1 100 20 119 1e-30 200\n\
                        query1 seqB 80.0 100 10 0 1 100 150 250 1e-10 100\n\
                        query1 seqC 90.0 50 5 0 1 50 80 31 1e-5 60\n";
        let hits = read_hits(&dir, contents, DataFileType::Blast, &db).unwrap();
        let seq_b = hits.get("seqB").unwrap();
        assert_placeholder(&seq_b, 250);
        assert_eq!(seq_b.queries.len(), 2);
        assert_placeholder(&hits.get("seqC").unwrap(), 80);
    }

    // Only the placeholder's ID is labelled as a missing sequence; any other ID missing
    // from the domain table is labelled as an unknown domain.
    #[test]
    fn unknown_domain_id_is_not_labelled_as_missing_sequence() {
        let db_domain = |domain| DbDomain { domain, clan: PLACEHOLDER_CLAN_ID, alifrom: 1, alito: 10, hmmfrom: 1,
            hmmto: 10, eval: 1e-5, full_match_start: true, full_match_end: true };
        let domains = db_domains_to_domains(&[db_domain(PLACEHOLDER_DOMAIN_ID), db_domain(42)], &HashMap::new());
        assert_eq!(domains[0].name, "Sequence not in annotation database");
        assert_eq!(domains[1].name, "Unknown domain (ID 42)");
    }

    // A database entry that can't be decoded fails the load rather than being treated as
    // a sequence that's missing from the database.
    #[test]
    fn undecodable_database_entry_is_an_error() {
        let (dir, _keyspace, db) = empty_annotations_db();
        db.insert("seqA", b"not msgpack").unwrap();
        let Err(err) = read_hits(&dir, DOMTBLOUT_LINE, DataFileType::DomTblOut, &db) else {
            panic!("an undecodable database entry was accepted");
        };
        assert!(err.contains("Error decoding sequence seqA"), "{}", err);
    }
}
